//! The closures a body declares, the counterpart of upstream's
//! `ClosureEmitter`: each nested `def` and lambda emitted where its
//! declaration stands, its lifted body's generator built beside the
//! enclosing one in the scope its declaration sees
//! ([`Emitter::emit_closure`]), a capturing one's storage built in the slot
//! its declaration makes ([`crate::closure_storage`]), and a closure called
//! by name ([`Emitter::nested_call`]) or read as a value
//! ([`Emitter::closure_value`]), as the MIR lowering's
//! `lower_direct_nested_call` and `load_nested_closure` build them. A
//! closure the walk never evaluates, a lambda in a compile-time argument,
//! is emitted once the walk ends ([`Emitter::emit_unreached_closures`]).
//!
//! The body of a capturing closure is its storage's method
//! ([`crate::closure_storage::StorageReceiver`]). Where that storage
//! declares its enclosing binders as its own
//! ([`ClosureStorage::moves_binders`]), every function lifted under it
//! moves its references to them once it is emitted
//! ([`Emitter::own_storage_binders`]). Refused, by label, are
//! `closure.storage_unheld` for a closure whose storage no slot of the body
//! holds, `closure.captures_without_storage` for a body capturing without
//! storage, and `closure.unregistered` for a declaration no scope
//! registers.

use std::collections::HashMap;

use pliron::context::Context;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::value::Value;

use mojito_checked::checked::{
    CheckedExpr, CheckedNodeId, CheckedOp, CheckedProgram, CheckedStmtId, CheckedStmtOp,
};
use mojito_common::token::SourceSpan;
use mojito_dialect::attr_type_replacer::replace_generator;
use mojito_dialect::kgen::ops::GeneratorOp;
use mojito_dialect::mojito::aggregate::ClosureMakeOp;
use mojito_dialect::types::import_type;
use mojito_hir::hir::HirExpr;
use mojito_ir::binders::EnclosingBinders;
use mojito_ir::closures::{
    ClosureStorage, NestedInfo, NestedNode, analyze_root_children, capture_parameters, def_of,
    scope_registry, shadowed_captures,
};
use mojito_ir::declare::DefaultSite;
use mojito_ir::origin_loans::anchors_call_arguments;
use mojito_ir::storage_binders::StorageBinders;
use mojito_types::origin::OwnerId;
use mojito_types::types::{Ty, TyArg};

use crate::calls::{FunctionCall, unnamed_param_args};
use crate::closure_storage::StorageReceiver;
use crate::emitter::{EmitError, EmitInput, Emitted, Emitter, emit_closure_body, failed, refused};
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
    /// reached yet, in declaration order, with its place among them all.
    children: Vec<(usize, NestedNode)>,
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
            children: children.into_iter().enumerate().collect(),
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
    /// closures it declares. A body with storage is the storage's method,
    /// whose synthesized members come first and its `__call__` witness right
    /// before it ([`crate::storage_members`]). Each of these moves its
    /// references to the enclosing binders the storage declares as its own
    /// ([`Self::own_storage_binders`]). A declaration the walk reached
    /// already, or one another scope declares, emits nothing.
    pub fn emit_closure(&mut self, ctx: &mut Context, declaration: CheckedStmtId) {
        let Some(position) = self
            .scope
            .children
            .iter()
            .position(|(_, child)| child.node == declaration)
        else {
            return;
        };
        let declared = self.scope.children.remove(position);
        self.emit_declared(ctx, declared);
    }

    /// Emit each closure of the body the walk did not reach, in
    /// declaration order, once the walk ends: a lambda in a compile-time
    /// argument, whose expression the walk never evaluates, and each
    /// closure past a construct the walk refused.
    pub fn emit_unreached_closures(&mut self, ctx: &mut Context) {
        for declared in std::mem::take(&mut self.scope.children) {
            self.emit_declared(ctx, declared);
        }
    }

    /// The declaration statement `declaration` of the closure `binding`
    /// declares, where the walk reaches it, as the lowering's `Def` arm
    /// builds it: its body emitted beside the enclosing one
    /// ([`Self::emit_closure`]), then its closure value stored in the
    /// declaration's slot: its storage ([`Emitter::closure_storage`]), or,
    /// for one without storage a sibling captures, its
    /// `mojito.closure_make`. Any other closure without storage makes its
    /// value at each use, so its declaration builds nothing. One no scope
    /// declares here is refused as `closure.unregistered`.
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
        let Some((name, at)) = self.tables.statement(declaration).and_then(|statement| {
            let CheckedStmtOp::Def(def) = &statement.op else {
                return None;
            };
            Some((def.name.clone(), statement.location()))
        }) else {
            return self.refuse("closure.unregistered");
        };
        let (value, ty) = match &info.storage {
            Some(storage) => (
                self.closure_storage(ctx, &info, storage, &at)?,
                storage.instance_ty.clone(),
            ),
            None if info.slotted => {
                let Some(ty) = info.callable_ty.clone() else {
                    return self.refuse("expr.untyped");
                };
                let value = self.made_closure(ctx, &info, (Vec::new(), &ty), &at)?;
                (value, ty)
            }
            None => return Ok(()),
        };
        let slot = self.declare_binding_slot(ctx, info.binding, &name)?;
        self.slot_tys.insert(slot, ty.clone());
        self.store_binding(ctx, slot, value, &ty)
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
    /// it: a direct call of its lifted body, on the storage this frame holds
    /// when the closure has one ([`Emitter::closure_receiver`]), binding its
    /// own parameters from the call's solved arguments, its `kgen.call`'s
    /// result typed `result` when given, else as the node. A closure
    /// capturing without storage is refused as
    /// `closure.captures_without_storage`.
    pub fn nested_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        info: &NestedInfo,
        result: Option<Ty>,
    ) -> Result<Value, EmitError> {
        if info.storage.is_none() && !info.captures.is_empty() {
            return self.refuse("closure.captures_without_storage");
        }
        let (CheckedOp::Call { param_args, .. } | CheckedOp::Invoke { param_args, .. }) = &node.op
        else {
            return self.refuse("expr.Call");
        };
        let Some((args, keywords)) = node.op.call_arguments() else {
            return self.refuse("expr.Call");
        };
        self.refuse_call_shapes(node, result.as_ref())?;
        let arguments = node
            .op
            .callee()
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
                closure: Some(info.clone()),
                keywords: keywords.to_vec(),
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

    /// The value of the closure `info` read by node `node`, typed `ty`, else
    /// as the closure's function type, else as the node, as the lowering's
    /// `load_nested_closure` reads it: the slot holding it, read by a shared
    /// borrow when its declaration made one, and through the reference a
    /// capture's slot holds, unless the compile-time
    /// `arguments` a bracket bound select an instance of its own; else a
    /// `mojito.closure_make` of its lifted body at them
    /// ([`Self::made_closure`]). A closure whose storage no frame holds is
    /// refused as `closure.storage_unheld`, and one capturing without
    /// storage as `closure.captures_without_storage`.
    pub fn closure_value(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        info: &NestedInfo,
        (arguments, ty): (Vec<TyArg>, Option<Ty>),
    ) -> Result<Value, EmitError> {
        let held = self
            .owner_slots
            .get(&info.binding)
            .copied()
            .filter(|_| arguments.is_empty() || info.storage.is_some());
        let Some(ty) = ty
            .or_else(|| match held {
                Some(_) => info.callable_ty.clone(),
                None => info.contract.clone(),
            })
            .or_else(|| node.ty.clone())
        else {
            return self.refuse("expr.untyped");
        };
        let location = node.location();
        match held {
            Some(slot) if self.runtime_aliases.contains(&slot) => {
                let Some(slot_ty) = self.slot_tys.get(&slot).cloned() else {
                    return self.refuse("expr.untyped");
                };
                let value = self.referent(ctx, slot, (&slot_ty, &ty), &location)?;
                self.value_tys.insert(value, ty);
                Ok(value)
            }
            Some(slot) => self.borrowed_slot(ctx, slot, &ty, &location),
            None if info.storage.is_some() => self.refuse("closure.storage_unheld"),
            None if !info.captures.is_empty() => self.refuse("closure.captures_without_storage"),
            None => self.made_closure(ctx, info, (arguments, &ty), &location),
        }
    }

    /// The value of lambda `node`, whose hidden `def` is statement `def`,
    /// where it stands: a capturing one's storage, built in a slot of its
    /// own ([`Emitter::lambda_slot`]) and taken out of it, as the
    /// lowering's `lambda_storage_value` takes it; else its closure emitted
    /// there ([`Self::emit_closure`]), then its closure value
    /// ([`Self::closure_value`]). A lambda no scope registers is refused as
    /// `closure.unregistered`.
    pub fn lambda_value(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        def: CheckedStmtId,
    ) -> Result<Value, EmitError> {
        if let Some(slot) = self.lambda_slot(ctx, node, def)? {
            return self.slot_forward(ctx, slot, &node.location());
        }
        self.emit_closure(ctx, def);
        let Some(info) = self.named_closure(node).cloned() else {
            return self.refuse("closure.unregistered");
        };
        self.closure_value(ctx, node, &info, (Vec::new(), None))
    }

    /// The `mojito.closure_make` of the lifted body of the closure `info`,
    /// which captures nothing, at compile-time `arguments`, typed `ty`, at
    /// `location`, as the lowering's `emit_nested_instance_closure` makes
    /// it.
    fn made_closure(
        &mut self,
        ctx: &mut Context,
        info: &NestedInfo,
        (arguments, ty): (Vec<TyArg>, &Ty),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let callee = self.callee_symbol(ctx, &info.mangled, &arguments)?;
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let op = ClosureMakeOp::new(ctx, callee, Vec::new(), handle).get_operation();
        let result = self.fresh(location, None);
        self.define(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty.clone());
        Ok(value)
    }

    /// Emit the closure `node` declares, the body's closure at `place`
    /// ([`Self::emit_closure`]).
    fn emit_declared(&mut self, ctx: &mut Context, (place, node): (usize, NestedNode)) {
        let Some(info) = self.scope.registry.get(&node.binding).cloned() else {
            return;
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
        if info.storage.is_none() && !info.captures.is_empty() {
            let mut functions = emit_defaults(ctx, &input, sites);
            let construct = refused(&info.mangled, "closure.captures_without_storage");
            functions.push((info.mangled, Err(construct)));
            self.closures.push((place, functions));
            return;
        }
        let statement = self.tables.statement(node.node);
        let storage = info
            .storage
            .as_ref()
            .zip(statement)
            .map(|(storage, statement)| {
                let (_, writes) = capture_parameters(&info.captures, &self.scope.registry);
                StorageReceiver {
                    storage,
                    captures: &info.captures,
                    shadowed: shadowed_captures(&info.captures, &writes),
                    location: statement.location(),
                }
            });
        let mut functions = storage
            .as_ref()
            .map_or_else(Vec::new, |storage| storage.emit_members(ctx, &input));
        functions.extend(emit_defaults(ctx, &input, sites));
        if let Some(storage) = &storage {
            functions.extend(storage.emit_call_witness(ctx, &input, def));
        }
        match ClosureScope::declared(node.children, binders, &self.scope.registry) {
            Ok(scope) => functions.extend(emit_closure_body(
                ctx,
                &input,
                (&info.mangled, def),
                storage,
                scope,
            )),
            Err(message) => functions.push(failed(&info.mangled, message)),
        }
        if let Some(storage) = info.storage.as_ref().filter(|it| it.moves_binders()) {
            self.own_storage_binders(ctx, storage, &mut functions);
        }
        self.closures.push((place, functions));
    }

    /// Move the enclosing binders `storage` declares as its own in each of
    /// `functions`, those emitted under it, once they are emitted, as
    /// upstream's `liftClosure` replaces them: every reference in a value's
    /// type or an op's attribute, and one to a parameter such a binder
    /// types. The storages declared in its method moved theirs already.
    fn own_storage_binders(
        &self,
        ctx: &mut Context,
        storage: &ClosureStorage,
        functions: &mut [Emitted],
    ) {
        let mut binders = StorageBinders::new(&storage.param_decls, &storage.parameters);
        binders.retype(
            functions
                .iter()
                .filter_map(|(name, _)| self.declarations.function(name))
                .flat_map(|declaration| {
                    declaration
                        .param_decls
                        .iter()
                        .chain(&declaration.region_binders)
                }),
        );
        for (name, body) in functions {
            let Ok(op) = *body else {
                continue;
            };
            let Some(generator) = Operation::get_op::<GeneratorOp>(op, ctx) else {
                continue;
            };
            if let Err(error) = replace_generator(ctx, generator, &binders) {
                Operation::erase(op, ctx);
                *body = failed(name, error.err.to_string()).1;
            }
        }
    }
}
