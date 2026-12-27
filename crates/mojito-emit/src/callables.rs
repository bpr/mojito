//! Calls of a function value, the counterpart of upstream's call emission
//! over a callee that is an expression rather than a declared function: a
//! callable local, parameter, or compile-time binder called by name
//! ([`Emitter::named_value_call`]), and an invoked expression
//! ([`Emitter::invocation`]), a callable field or any other value.
//!
//! The callee is evaluated first, then the operands and the call's setup,
//! as a direct call's are ([`crate::calls`]). The call is a
//! `kgen.call_indirect` of the callee's value, or, when its type is a
//! parameter with a `def(...)` bound, which upstream reads as a trait whose
//! one requirement is `__call__(read self, ...)`, that requirement's
//! `mojito.call_method` on the callee's immutable `!lit.ref`
//! ([`Emitter::bound_callee`]). A generic callee's call carries the
//! contract its solved arguments instantiate
//! ([`mojito_dialect::callable_contract`]).
//!
//! What a call names, leaves out, or gathers in `**kwargs` is placed by
//! its function type ([`Emitter::place_value_operands`]): by the function
//! whose defaults the type holds
//! ([`mojito_types::types::FuncTy::defaults`]), whatever function the value
//! is, else by the type's own parameters.

use pliron::context::Context;
use pliron::op::Op;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_ast::call::ArgSlot;
use mojito_checked::checked::{
    CheckedCallee, CheckedConstruction, CheckedExpr, CheckedKwArg, CheckedNodeId, CheckedOp,
};
use mojito_checked::declaration::FunctionDeclaration;
use mojito_common::slot::VarId;
use mojito_common::token::SourceSpan;
use mojito_dialect::call_contract::{
    bound_callee, bound_requirement, callable_binders, callable_contract,
};
use mojito_dialect::callable_contract::applied_callable_contract;
use mojito_dialect::kgen::func::import_generator;
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::kgen::types::NoneType;
use mojito_dialect::lit::var::{Access, RefLoadOp};
use mojito_dialect::mojito::call::{
    CallIndirectAttr, MethodCallAttr, OptionalBound, OptionalConvention, PayloadParamArg,
    PayloadResultAdapter, import_spread, optional_name,
};
use mojito_dialect::mojito::slot::{self, PayloadUseMode, VarUseAttr};
use mojito_dialect::place::{Place, Proj, UseMode};
use mojito_dialect::types::{PayloadTyArg, import_ty_args, import_type};
use mojito_dialect::value::Const;
use mojito_hir::hir::HirExpr;

use crate::call_defaults::{DefaultBindings, value_bindings};
use crate::call_shape::{CallShape, ShapedCallee};
use crate::calls::{
    CallSetup, CallTail, CallTarget, child, raise_conversion, unnamed_param_args, written,
};
use crate::defaults::FilledCall;
use crate::emitter::{EmitError, Emitter};
use crate::exprs::callable_value;
use crate::loans::CalledOn;
use crate::methods::Address;
use crate::origin_loans::anchors_call_arguments;

/// The value a call calls: a function value, or the reference to a
/// `def(...)` bound's, the place it was read from, which the call borrows,
/// when it has one, and its type.
struct ValueCallee {
    value: Value,
    place: Option<Place>,
    ty: TypeHandle,
}

/// What a call of a value records beside its callee: the function the
/// check resolved it to, whether it returns a reference, and a generic
/// callee's binders, its instantiated contract, and the arguments bound to
/// them, and the position its `*args` collector is passed at.
#[derive(Default)]
struct ValueCall<'c> {
    resolved: Option<&'c str>,
    returns_reference: bool,
    decls: Option<TypeHandle>,
    contract: Option<TypeHandle>,
    arguments: Vec<PayloadTyArg>,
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
    /// names ([`Self::names_value`]), typed `result` when given, else as the
    /// node: a slot's value borrowed where it lies, as upstream passes a
    /// callee by reference, or a callable binder's parameter constant, which
    /// has no place. A `ref` binding the check gave an alias is refused.
    pub fn named_value_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        name: &str,
        result: Option<TypeHandle>,
    ) -> Result<Value, EmitError> {
        self.refuse_call_shapes(node, result)?;
        let location = node.location();
        if !self.names_local(node, name) {
            let Some((constant, ty)) = self.binders.callable(name) else {
                return self.refuse("callee.name");
            };
            let constant = Const::Param(constant);
            let ty = self.imported(ctx, &ty)?;
            let value = self.constant_at(ctx, &location, (Some(ty), None), &constant)?;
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
        let Some(ty) = self.slot_tys.get(&slot).copied() else {
            return self.refuse("callee.untyped");
        };
        let place = Place::root(slot, Some(ty));
        let value = if Self::is_callable_bound(ctx, ty) {
            self.bound_callee(ctx, &place, (&location, node))?
        } else if self.runtime_aliases.contains(&slot) {
            let referent = slot::referent(ctx, ty).unwrap_or(ty);
            let value = self.referent(ctx, slot, (ty, referent), &location)?;
            self.value_tys.insert(value, referent);
            value
        } else {
            self.borrowed_slot(ctx, slot, ty, &location)?
        };
        let callee = ValueCallee {
            value,
            place: Some(place),
            ty,
        };
        self.value_call(ctx, (expression, node), callee, result)
    }

    /// The invocation `node`, which `expression` evaluates, of its callee
    /// expression, typed `result` when given, else as the node: a construction
    /// through an initializer's witness (`T()`) is that witness's call
    /// ([`Self::initializer_witness_call`]); a field of a value is called from
    /// its own place; a capturing lambda, its storage built where it stands,
    /// is called as a declared closure is ([`Self::nested_call`]); and any
    /// other callee is its value, another lambda's held in a slot, from which
    /// it is called.
    pub fn invocation(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        result: Option<TypeHandle>,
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
        self.refuse_call_shapes(node, result)?;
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
            let Some(ty) = self.imported_option(ctx, callee_node.ty.as_ref())? else {
                return self.refuse("callee.untyped");
            };
            let mut place = self.place(ctx, object)?;
            place.project(Proj::Field(field.clone()), ty);
            let callee = self.placed_callee(ctx, place, ty, (&location, node))?;
            return self.value_call(ctx, (expression, node), callee, result);
        }
        let value = self.value(ctx, callee)?;
        let ty = match &callee_node.ty {
            Some(ty) => Some(self.imported(ctx, ty)?),
            None => self.value_tys.get(&value).copied(),
        };
        let Some(ty) = ty else {
            return self.refuse("callee.untyped");
        };
        let callee = if matches!(callee_node.op, CheckedOp::Lambda { .. }) {
            let slot = self.hold(ctx, value, ty)?;
            let place = Place::root(slot, Some(ty));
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
    /// calling `factory`, its `init_with=` argument: a factory through a
    /// `def(...)` bound where it lies, a local's value by a shared borrow of
    /// its slot, and any other expression's value.
    pub fn placed_payload(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        factory: &HirExpr,
        payload: TypeHandle,
    ) -> Result<Value, EmitError> {
        let core = self.handled(factory);
        let Some(factory_node) = self.tables.expression(core.node) else {
            return self.refuse("expr.unchecked");
        };
        let Some(ty) = self.imported_option(ctx, factory_node.ty.as_ref())? else {
            return self.refuse("callee.untyped");
        };
        let at = factory_node.location();
        let bound = Self::is_callable_bound(ctx, ty)
            .then(|| self.place(ctx, factory).ok())
            .flatten();
        let callee = match (bound, &factory_node.op) {
            (Some(place), _) => self.bound_callee(ctx, &place, (&at, factory_node))?,
            (None, CheckedOp::Identifier(name, _)) if self.names_local(factory_node, name) => {
                let slot = self.local_slot(factory_node)?;
                if self.runtime_aliases.contains(&slot) || self.aliases.contains_key(&slot) {
                    self.value(ctx, factory)?
                } else {
                    self.borrowed_slot(ctx, slot, ty, &at)?
                }
            }
            _ => self.value(ctx, factory)?,
        };
        let dest = self.fresh(&node.location(), None);
        let target = self.call_target(ctx, ty, ValueCall::default())?;
        self.call_op(ctx, target, vec![callee], (dest, payload), (None, None))
    }

    /// The callee of type `ty` at `place`, read for call `node` at
    /// `location`: its value, or a `def(...)` bound's reference
    /// ([`Self::bound_callee`]).
    fn placed_callee(
        &mut self,
        ctx: &mut Context,
        place: Place,
        ty: TypeHandle,
        (location, node): (&SourceSpan, &CheckedExpr),
    ) -> Result<ValueCallee, EmitError> {
        let value = if Self::is_callable_bound(ctx, ty) {
            self.bound_callee(ctx, &place, (location, node))?
        } else {
            let value = self.load_place(ctx, &place, ty, (location, place.root))?;
            self.value_tys.insert(value, ty);
            value
        };
        Ok(ValueCallee {
            value,
            place: Some(place),
            ty,
        })
    }

    /// The receiver a `def(...)` bound's `__call__` takes of the callee at
    /// `place`, call `node`'s at `location`: the place's immutable
    /// reference, or the one a reference parameter, a `ref` binding, or a
    /// capture's slot holds.
    fn bound_callee(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        (location, node): (&SourceSpan, &CheckedExpr),
    ) -> Result<Value, EmitError> {
        self.place_receiver(ctx, place, (location, node), Some(Address::IMMUTABLE))
    }

    /// The value of slot `slot`, typed `ty`, read at `location` by a
    /// shared borrow: a call neither copies nor consumes its callee.
    pub fn borrowed_slot(
        &mut self,
        ctx: &mut Context,
        slot: VarId,
        ty: TypeHandle,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let read = self.fresh(location, Some(slot));
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::BorrowShared),
            constructor: optional_name(None),
        });
        let op = RefLoadOp::new(ctx, self.slot(slot)?, Some(access), ty).get_operation();
        self.define(ctx, op, &[read]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// The call `node`, which `expression` evaluates, of `callee`, already
    /// built: its operands, the interior invalidations it makes, its call op
    /// ([`Self::value_target`]), the loans it transfers, the callee's place
    /// its receiver's, and, when it raises, its error region.
    fn value_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        callee: ValueCallee,
        result: Option<TypeHandle>,
    ) -> Result<Value, EmitError> {
        let Some((args, keywords)) = node.op.call_arguments() else {
            return self.refuse("expr.Call");
        };
        let written = written(args, keywords);
        let instantiated = self.call_instantiation(ctx, node.op.callee(), callee.ty)?;
        let contract =
            instantiated.map_or_else(|| slot::peeled(ctx, callee.ty), |(contract, _)| contract);
        let declared = node
            .op
            .callee()
            .and_then(|callee| callee.callable_defaults.as_deref())
            .and_then(|source| Some((source, self.declarations.function(&source.symbol)?)));
        let shape = match declared {
            Some((_, declaration)) => Some(self.shape(ctx, ShapedCallee::Declared(declaration))?),
            None => {
                callable_contract(ctx, contract).and_then(|func| CallShape::of_value(ctx, &func))
            }
        };
        let bindings = match (declared, &shape) {
            (Some((source, declaration)), Some(shape)) => import_ty_args(ctx, &source.arguments)
                .and_then(|arguments| {
                    value_bindings(
                        ctx,
                        (&source.symbol, &arguments),
                        (declaration, shape),
                        self.name,
                        self.declarations,
                    )
                })
                .map_err(|error| self.failed(&error))?,
            _ => DefaultBindings::default(),
        };
        let filled = self.place_value_operands(
            ctx,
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
        let invalidations = self.call_invalidations(expression, node, &written);
        let edge = self.raise_edge(
            ctx,
            (
                self.imported_option(ctx, node.effects.raises.as_ref())?,
                raise_conversion(node),
            ),
            &location,
        )?;
        let Some(ty) = self.or_imported(ctx, result, node.ty.as_ref())? else {
            return self.refuse("expr.untyped");
        };
        let placed: Vec<Option<CheckedNodeId>> = filled.operands(
            &written.iter().copied().map(Some).collect::<Vec<_>>(),
            &vec![None; filled.built()],
        );
        let called_on = callee.place.map(|place| CalledOn::Root(place.root));
        let roots = self.transfer_roots(ctx, expression, node, called_on, &placed)?;
        self.called.insert(node.id);
        self.call_sites.insert(location.clone().without_syntax());
        let target = self.value_target(ctx, node, callee.ty, filled.collector_position())?;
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
        let captures = self.call_captures(ctx, node)?;
        self.collecting_call_op(
            ctx,
            (target, operands, collector),
            (dest, ty),
            CallTail {
                invalidations,
                edge: edge.as_ref(),
                transfers: Some((node, &roots)),
                captures,
            },
        )
    }

    /// The order a call through a value of `shape`, its function type's when
    /// it is one, passes its `positional` operands and its `keywords`' in,
    /// with the collectors of its `*args` and `**kwargs`: against `declared`,
    /// the function whose defaults the type holds, each argument the call
    /// leaves out filled under `bindings`, an instance method's receiver
    /// passed first; else against the type itself, which leaves none out.
    fn place_value_operands(
        &self,
        ctx: &Context,
        (shape, declared): (Option<&CallShape>, Option<&FunctionDeclaration>),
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
                ctx,
                shape,
                || Ok(bindings.clone()),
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

    /// What call `node` of a value of type `callee_ty` calls: the `__call__`
    /// requirement of a `def(...)` bound the check resolved to it, else the
    /// function value itself, its `*args` collector passed as operand
    /// `spread`.
    fn value_target(
        &self,
        ctx: &Context,
        node: &CheckedExpr,
        callee_ty: TypeHandle,
        spread: Option<usize>,
    ) -> Result<CallTarget, EmitError> {
        let (CheckedOp::Call { param_args, .. } | CheckedOp::Invoke { param_args, .. }) = &node.op
        else {
            return self.refuse("expr.Call");
        };
        let instantiated = self.call_instantiation(ctx, node.op.callee(), callee_ty)?;
        let (contract, arguments) = instantiated.unzip();
        let call = ValueCall {
            resolved: node.op.callable_target(),
            returns_reference: node
                .op
                .selected_call()
                .is_some_and(|contract| contract.reference_result.is_some()),
            decls: Some(callable_binders(ctx, callee_ty)),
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
        callee_ty: TypeHandle,
        call: ValueCall<'_>,
    ) -> Result<CallTarget, EmitError> {
        let failed = |error| self.failed(&error);
        let param_decls = match call.decls {
            Some(decls) => decls,
            None => import_generator(ctx, &[], NoneType::get(ctx).into()).map_err(failed)?,
        };
        let spread = import_spread(call.spread).map_err(failed)?;
        if let Some(requirement) = self.called_bound_requirement(ctx, callee_ty, call.resolved)? {
            return Ok(CallTarget::Bound(MethodCallAttr {
                method: "__call__".to_string(),
                resolved: optional_name(Some(&requirement)),
                refresult: call.returns_reference,
                result_adapter: PayloadResultAdapter::Absent,
                recv_writes: false,
                receiver_convention: OptionalConvention::Absent,
                param_decls,
                instantiated_args: call.arguments,
                spread,
                refined_bound: OptionalBound::Absent,
                param_args: call.param_args,
            }));
        }
        Ok(CallTarget::Value(CallIndirectAttr {
            resolved: optional_name(call.resolved),
            param_decls,
            instantiated_args: call.arguments,
            instantiated_contract: call
                .contract
                .map_or(OptionalType::Absent, OptionalType::Some),
            spread,
            param_args: call.param_args,
        }))
    }

    /// The instantiation a call of `callee` through a value of the generic
    /// callable type `callable_ty` carries, as Mojo's `#kgen.bind_params`
    /// does.
    ///
    /// It is the contract the check recorded on `callee`, or the one its
    /// solved arguments instantiate, with those arguments in declaration
    /// order. A `def[...]` binder, a generic lambda or nested `def`, an
    /// expression callee, and a value of a `def[...]` bound all carry one;
    /// `None` for a callee that is not generic, or a call the check left
    /// unsolved.
    fn call_instantiation(
        &self,
        ctx: &Context,
        callee: Option<&CheckedCallee>,
        callable_ty: TypeHandle,
    ) -> Result<Option<(TypeHandle, Vec<PayloadTyArg>)>, EmitError> {
        let failed = |error| self.failed(&error);
        let Some(callee) = callee else {
            return Ok(None);
        };
        if let Some((contract, arguments)) = &callee.callable_contract {
            let contract = import_type(ctx, contract).map_err(failed)?;
            let arguments = import_ty_args(ctx, arguments).map_err(failed)?;
            return Ok(Some((contract, arguments)));
        }
        let Some(arguments) = &callee.instantiated_args else {
            return Ok(None);
        };
        let arguments = import_ty_args(ctx, arguments).map_err(failed)?;
        Ok(applied_callable_contract(ctx, callable_ty, &arguments)
            .map(|contract| (contract, arguments)))
    }

    /// The requirement a call through a value of type `callee` calls, when the
    /// check resolved it to `resolved`: a `def(...)` bound's `__call__`.
    ///
    /// `None` for a callee that is no such bound's, or a call resolved to
    /// another function, which calls the value itself.
    fn called_bound_requirement(
        &self,
        ctx: &Context,
        callee: TypeHandle,
        resolved: Option<&str>,
    ) -> Result<Option<String>, EmitError> {
        Ok(bound_requirement(ctx, callee)
            .map_err(|error| self.failed(&error))?
            .filter(|requirement| resolved.is_none_or(|target| target == requirement)))
    }

    /// Whether `ty`, through any references, is a type parameter with a
    /// `def(...)` bound ([`bound_callee`]).
    fn is_callable_bound(ctx: &Context, ty: TypeHandle) -> bool {
        bound_callee(ctx, ty).is_some()
    }
}
