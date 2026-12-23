//! The closures a body declares, the counterpart of upstream's
//! `ClosureEmitter`: each nested `def` and lambda emitted where its
//! declaration stands, its lifted body's generator built beside the
//! enclosing one in the scope its declaration sees
//! ([`Emitter::emit_closure`]), and a closure without storage called by
//! name ([`Emitter::nested_call`]) or read as a value
//! ([`Emitter::closure_value`]), as the MIR lowering's
//! `lower_direct_nested_call` and `emit_nested_instance_closure` build
//! them. A closure the walk never evaluates, a lambda in a compile-time
//! argument, is emitted once the walk ends
//! ([`Emitter::emit_unreached_closures`]).
//!
//! A closure's storage, its captures, and its storage's method, which a
//! capturing `def` or lambda builds, are refused by label: `closure.storage`
//! for its declaration, `closure.storage_call`, `closure.storage_read`,
//! and `closure.lambda_storage` for its uses, `closure.method` for its
//! body, `closure.default` for the functions lifted for its defaults,
//! `closure.captures_without_storage` for a body capturing without
//! storage, `closure.slotted` for one a sibling captures, and
//! `closure.unregistered` for a declaration no scope registers.

use std::collections::HashMap;

use pliron::context::Context;
use pliron::op::Op;
use pliron::value::Value;

use mojito_checked::checked::{
    CheckedExpr, CheckedNodeId, CheckedOp, CheckedProgram, CheckedStmtId,
};
use mojito_dialect::mojito::aggregate::ClosureMakeOp;
use mojito_dialect::types::import_type;
use mojito_hir::hir::HirExpr;
use mojito_ir::binders::EnclosingBinders;
use mojito_ir::closures::{NestedInfo, NestedNode, analyze_root_children, def_of, scope_registry};
use mojito_ir::declare::DefaultSite;
use mojito_ir::origin_loans::anchors_call_arguments;
use mojito_types::origin::OwnerId;
use mojito_types::types::{Ty, TyArg};

use crate::calls::{FunctionCall, unnamed_param_args};
use crate::emitter::{EmitError, EmitInput, Emitter, emit_closure_body, failed};
use crate::thunks::emit_defaults;

/// The closures a body sees: the binders its declaration begins with,
/// which a closure it declares extends, the closures in scope by the
/// binding each declares, and the body's own declarations not emitted yet.
#[derive(Default)]
pub struct ClosureScope {
    pub binders: EnclosingBinders,
    /// The body's own closures, then those of the declarations enclosing
    /// it ([`scope_registry`]).
    pub registry: HashMap<OwnerId, NestedInfo>,
    /// Each of the body's own closure declarations the walk has not
    /// reached yet, in declaration order.
    children: Vec<NestedNode>,
}

impl ClosureScope {
    /// The scope of a lowering unit's body, whose statements are
    /// `statements` and whose declaration binds `binders`.
    ///
    /// # Errors
    ///
    /// A closure whose storage the check recorded no uses for
    /// ([`scope_registry`]).
    pub fn of_unit(
        checked: &CheckedProgram,
        statements: &[CheckedStmtId],
        binders: EnclosingBinders,
    ) -> Result<Self, String> {
        Self::declared(
            analyze_root_children(checked, statements, None),
            binders,
            &HashMap::new(),
        )
    }

    /// The scope of a function lifted for the expression of node `node`,
    /// after its `prologue`, over `binders`: it calls the nested `def`s
    /// `callables` registers.
    ///
    /// # Errors
    ///
    /// As [`Self::of_unit`].
    pub fn of_expression(
        checked: &CheckedProgram,
        (prologue, node): (&[CheckedStmtId], CheckedNodeId),
        binders: EnclosingBinders,
        callables: &HashMap<OwnerId, NestedInfo>,
    ) -> Result<Self, String> {
        Self::declared(
            analyze_root_children(checked, prologue, Some(node)),
            binders,
            callables,
        )
    }

    /// The scope of a body declaring `children`, binding `binders`, in a
    /// scope registering `inherited`.
    fn declared(
        children: Vec<NestedNode>,
        binders: EnclosingBinders,
        inherited: &HashMap<OwnerId, NestedInfo>,
    ) -> Result<Self, String> {
        let mut errors = Vec::new();
        let registry = scope_registry(&children, inherited, &mut errors);
        if let Some(error) = errors.into_iter().next() {
            return Err(error);
        }
        Ok(Self {
            binders,
            registry,
            children,
        })
    }
}

impl Emitter<'_> {
    /// The closure `binding` declares, when one is in scope.
    pub fn closure(&self, binding: Option<OwnerId>) -> Option<&NestedInfo> {
        self.scope.registry.get(&binding?)
    }

    /// Emit the closure statement `declaration` declares, where the walk
    /// reaches it, as upstream's `ClosureEmitter::emitClosure` emits it:
    /// its lifted body's generator, framed in the scope its declaration
    /// sees (its enclosing body's binders, then its region's `comptime
    /// for` indices and its own, and the closures registered there), after
    /// the functions lifted for its parameters' defaults, then those of the
    /// closures it declares. A body with storage is refused as
    /// `closure.method`, and its defaults as `closure.default`. A declaration the walk reached already, or one
    /// another scope declares, emits nothing.
    pub fn emit_closure(&mut self, ctx: &mut Context, declaration: CheckedStmtId) {
        let Some(position) = self
            .scope
            .children
            .iter()
            .position(|child| child.node == declaration)
        else {
            return;
        };
        let node = self.scope.children.remove(position);
        self.emit_declared(ctx, node);
    }

    /// Emit each closure of the body the walk did not reach, in
    /// declaration order, once the walk ends: a lambda in a compile-time
    /// argument, whose expression the walk never evaluates, and each
    /// closure past a construct the walk refused.
    pub fn emit_unreached_closures(&mut self, ctx: &mut Context) {
        for node in std::mem::take(&mut self.scope.children) {
            self.emit_declared(ctx, node);
        }
    }

    /// The declaration statement `declaration` of the closure `binding`
    /// declares, where the walk reaches it, as the lowering's `Def` arm
    /// builds one without storage: nothing in the enclosing body, its
    /// body emitted beside it ([`Self::emit_closure`]). One with storage
    /// is refused as `closure.storage`, one a sibling captures as
    /// `closure.slotted`, and one no scope declares here as
    /// `closure.unregistered`.
    pub fn closure_declaration(
        &mut self,
        ctx: &mut Context,
        declaration: CheckedStmtId,
        binding: Option<OwnerId>,
    ) -> Result<(), EmitError> {
        let Some(info) = self
            .closure(binding)
            .filter(|info| info.materialized_here)
            .cloned()
        else {
            return self.refuse("closure.unregistered");
        };
        self.emit_closure(ctx, declaration);
        if info.storage.is_some() {
            return self.refuse("closure.storage");
        }
        if info.slotted {
            return self.refuse("closure.slotted");
        }
        Ok(())
    }

    /// The closure a bracket `node` over the name `object` reads as a
    /// value (`inner[4]`), as the lowering's `access_family` tests the
    /// nested registry before reading a function constant.
    pub fn nested_bracket(&self, node: &CheckedExpr, object: CheckedNodeId) -> Option<NestedInfo> {
        let info = self.closure(node.binding)?;
        matches!(
            self.tables.expression(object)?.op,
            CheckedOp::Identifier(..)
        )
        .then(|| info.clone())
    }

    /// The call `node`, which `expression` evaluates, of the closure
    /// `info` by name, as the lowering's `lower_direct_nested_call` builds
    /// one without storage or captures: a direct call of its lifted body,
    /// binding its own parameters from the call's solved arguments, its
    /// `kgen.call`'s result typed `result` when given, else as the node.
    /// A closure with storage is refused as `closure.storage_call`, one
    /// capturing without storage as `closure.captures_without_storage`.
    pub fn nested_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        info: &NestedInfo,
        result: Option<Ty>,
    ) -> Result<Value, EmitError> {
        if info.storage.is_some() {
            return self.refuse("closure.storage_call");
        }
        if !info.captures.is_empty() {
            return self.refuse("closure.captures_without_storage");
        }
        let CheckedOp::Call {
            param_args,
            args,
            kwargs,
            selected,
            ..
        } = &node.op
        else {
            return self.refuse("expr.Call");
        };
        let callee = selected.as_deref();
        self.refuse_call_shapes(node, callee, result.as_ref())?;
        let arguments = callee
            .and_then(|callee| {
                callee
                    .callable_contract
                    .as_ref()
                    .map(|(_, arguments)| arguments.clone())
                    .or_else(|| callee.instantiated_args.clone())
            })
            .unwrap_or_default();
        self.function_call(
            ctx,
            (expression, node),
            args,
            &info.mangled,
            FunctionCall {
                keywords: kwargs.clone(),
                copies: false,
                arguments,
                param_args: unnamed_param_args(param_args),
                receiver: None,
                result,
                anchors: anchors_call_arguments(node),
                transfers: true,
            },
        )
    }

    /// The value of the closure `info` without storage, read by node
    /// `node`, as the lowering's `emit_nested_instance_closure` makes it:
    /// a `mojito.closure_make` of its lifted body at the compile-time
    /// `arguments` a bracket bound, capturing nothing, typed `ty`, else as
    /// the closure's function type, else as the node. A closure with
    /// storage is refused as `closure.storage_read`, one capturing without
    /// storage as `closure.captures_without_storage`, and one a sibling
    /// captures as `closure.slotted`.
    pub fn closure_value(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        info: &NestedInfo,
        (arguments, ty): (Vec<TyArg>, Option<Ty>),
    ) -> Result<Value, EmitError> {
        if info.storage.is_some() {
            return self.refuse("closure.storage_read");
        }
        if !info.captures.is_empty() {
            return self.refuse("closure.captures_without_storage");
        }
        if info.slotted {
            return self.refuse("closure.slotted");
        }
        let Some(ty) = ty
            .or_else(|| info.contract.clone())
            .or_else(|| node.ty.clone())
        else {
            return self.refuse("expr.untyped");
        };
        let callee = self.callee_symbol(ctx, &info.mangled, &arguments)?;
        let handle = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let op = ClosureMakeOp::new(ctx, callee, Vec::new(), handle).get_operation();
        let result = self.fresh(&node.location(), None);
        self.define(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// The value of lambda `node`, whose hidden `def` is statement `def`,
    /// where it stands: its closure emitted there
    /// ([`Self::emit_closure`]), then, for one without storage, its
    /// closure value ([`Self::closure_value`]). A lambda with storage is
    /// refused as `closure.lambda_storage`, and one no scope registers as
    /// `closure.unregistered`.
    pub fn lambda_value(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        def: CheckedStmtId,
    ) -> Result<Value, EmitError> {
        self.emit_closure(ctx, def);
        let binding = self
            .tables
            .statement(def)
            .and_then(|statement| statement.binding);
        let Some(info) = self.closure(binding).cloned() else {
            return self.refuse("closure.unregistered");
        };
        if info.storage.is_some() {
            return self.refuse("closure.lambda_storage");
        }
        self.closure_value(ctx, node, &info, (Vec::new(), None))
    }

    /// Emit the closure `node` declares ([`Self::emit_closure`]).
    fn emit_declared(&mut self, ctx: &mut Context, node: NestedNode) {
        let Some(info) = self.scope.registry.get(&node.binding).cloned() else {
            return;
        };
        let refused = |construct: &str| {
            Err(EmitError::Refused {
                body: info.mangled.clone(),
                construct: construct.to_string(),
            })
        };
        let def = def_of(self.program, node.node);
        let binders = self
            .scope
            .binders
            .with_loops(&node.loop_indices)
            .with(def.signature.argument_binders());
        let input = EmitInput {
            checked: self.program,
            declarations: self.declarations,
            locate: self.locate,
        };
        let sites = def
            .params
            .iter()
            .enumerate()
            .map(|(index, parameter)| DefaultSite {
                checked: self.program,
                owner: &info.mangled,
                parameter: &parameter.name,
                default: node.default(index),
                binders: &binders,
                ty: def.signature.param(index),
            });
        // A default of a closure with storage reads binders its storage
        // declares, not the function lifted for it.
        let defaults =
            emit_defaults(ctx, &input, sites)
                .into_iter()
                .map(|(name, body)| match &info.storage {
                    Some(_) => (name, refused("closure.default")),
                    None => (name, body),
                });
        self.closures.extend(defaults);
        if info.storage.is_some() {
            self.closures
                .push((info.mangled.clone(), refused("closure.method")));
            return;
        }
        if !info.captures.is_empty() {
            self.closures.push((
                info.mangled.clone(),
                refused("closure.captures_without_storage"),
            ));
            return;
        }
        let scope = match ClosureScope::declared(node.children, binders, &self.scope.registry) {
            Ok(scope) => scope,
            Err(message) => {
                self.closures.push(failed(&info.mangled, message));
                return;
            }
        };
        self.closures
            .extend(emit_closure_body(ctx, &input, (&info.mangled, def), scope));
    }
}
