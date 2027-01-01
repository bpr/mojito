//! The closures a body declares, the counterpart of upstream's
//! `ClosureEmitter`: each nested `def` and lambda emitted where its
//! declaration stands, its lifted body's generator built beside the
//! enclosing one in the scope its declaration sees
//! ([`Emitter::emit_closure`]), a capturing one's storage built in the slot
//! its declaration makes ([`crate::closure_storage`]), and a closure called
//! by name ([`Emitter::nested_call`]) or read as a value
//! ([`Emitter::closure_value`]). A body learns of a closure where its walk
//! reaches the statement or the expression that declares it
//! ([`Emitter::take_statement`], [`Emitter::take_expression`]). One it never
//! evaluates, a lambda in a compile-time argument, is emitted once the
//! statement is built ([`Emitter::emit_unreached_closures`]), and those of a
//! suite nothing builds where the suite stands ([`Emitter::take_dead_parts`]).
//!
//! A nested `def` is an open statement of the body around it ([`OpenClosure`]),
//! whose own statements are steps of its body: it is begun as its suite is
//! entered ([`Emitter::enter_closure`]), and ended, and its value held, as it
//! closes ([`Emitter::close_def`]). A lambda's body is its one statement, and it
//! is emitted whole.
//!
//! The body of a capturing closure is its storage's method
//! ([`crate::closure_storage::StorageReceiver`]), which is built once the body
//! is, as upstream's `liftClosure` runs over a finished body. Every function
//! lifted under it then moves its references to the enclosing binders and the
//! captured origins the storage declares as its own
//! ([`Emitter::own_storage_binders`]). Refused, by label, are
//! `closure.storage_unheld` for a closure whose storage no slot of the body
//! holds, `closure.captures_without_storage` for a body capturing without
//! storage, and `closure.unregistered` for a declaration no scope
//! registers.

use mojito_checked::ast_type::AstType;
use mojito_dialect::types::PayloadTyArg;
use std::collections::HashMap;

use pliron::context::Context;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_checked::checked::{
    CheckedExpr, CheckedNodeId, CheckedOp, CheckedStmt, CheckedStmtId, CheckedStmtOp,
};
use mojito_checked::steps::StmtPart;
use mojito_checked::unit::CheckedBody;
use mojito_common::owner::OwnerId;
use mojito_common::token::SourceSpan;
use mojito_dialect::attr_type_replacer::{Replacement, replace_generator};
use mojito_dialect::kgen::ops::GeneratorOp;
use mojito_dialect::mojito::aggregate::ClosureMakeOp;
use mojito_symbol::symbol::closure_storage_name;

use crate::binders::EnclosingBinders;
use crate::calls::{FunctionCall, unnamed_param_args};
use crate::closure_analysis::{
    ClosureStorage, NestedInfo, NestedNode, analyze_node, def_of, inherited_registry, register,
};
use crate::closure_storage::StorageReceiver;
use crate::declare::DefaultSite;
use crate::emitter::{EmitError, Emitted, Emitter, OpenUnit, failed, open_closure_body, refused};
use crate::expr_tree::ExprTree;
use crate::origin_loans::anchors_call_arguments;
use crate::storage_binders::StorageReplacement;
use crate::thunks::{emit_defaults, emit_thunks};

/// The closures a body sees: the binders its declaration begins with,
/// which a closure it declares extends, the closures in scope by the
/// binding each declares, as far as its walk has reached, and the body's own
/// declarations not emitted yet.
pub struct ClosureScope {
    pub binders: EnclosingBinders,
    /// The body's own closures, then those of the declarations enclosing
    /// it ([`register`], [`inherited_registry`]).
    pub registry: HashMap<OwnerId, NestedInfo>,
    /// The body's own closures registered and not emitted yet, each with its
    /// place among them all, in that order.
    pending: Vec<(usize, NestedNode)>,
    /// How many closures of its own the body registered.
    registered: usize,
}

impl ClosureScope {
    /// The scope of a body over `binders`, before its first statement, in the
    /// scope registering `enclosing`.
    pub fn new(binders: EnclosingBinders, enclosing: &HashMap<OwnerId, NestedInfo>) -> Self {
        Self {
            binders,
            registry: inherited_registry(enclosing),
            pending: Vec::new(),
            registered: 0,
        }
    }

    /// The scope of a body the compiler synthesizes, which declares no
    /// closure and reads no binder by name.
    pub fn synthesized(ctx: &Context) -> Self {
        Self::new(EnclosingBinders::new(ctx), &HashMap::new())
    }

    /// The scope of a function lifted for the expression of node `node`, over
    /// `binders`: it calls the nested `def`s `callables` registers, and
    /// declares the lambdas of that expression. Those of its prologue are its
    /// owner's.
    ///
    /// # Errors
    ///
    /// As [`Self::register`].
    pub fn of_expression(
        ctx: &Context,
        checked: CheckedBody<'_>,
        node: CheckedNodeId,
        binders: EnclosingBinders,
        callables: &HashMap<OwnerId, NestedInfo>,
    ) -> Result<Self, String> {
        let mut scope = Self::new(binders, callables);
        for def in checked.tables().lifted_lambda_defs(ctx, node) {
            scope.register(ctx, checked, def)?;
        }
        Ok(scope)
    }

    /// Register the closure statement `declaration` declares, which the walk
    /// reached. One registered already, by the pattern of an earlier
    /// alternative, stays as it is.
    ///
    /// # Errors
    ///
    /// A closure whose storage the check recorded no uses for ([`register`]).
    fn register(
        &mut self,
        ctx: &Context,
        checked: CheckedBody<'_>,
        declaration: CheckedStmtId,
    ) -> Result<(), String> {
        let child = analyze_node(ctx, checked, declaration);
        if (self.registry.get(&child.binding)).is_some_and(|info| info.materialized_here) {
            return Ok(());
        }
        let registered = register(ctx, &mut self.registry, &child);
        self.pending.push((self.registered, child));
        self.registered += 1;
        registered
    }
}

/// The functions of a closure its body emitted.
pub struct EmittedClosure {
    /// Its place among the closures the body declares, in whose order their
    /// functions follow the body's own.
    pub place: usize,
    pub declaration: CheckedStmtId,
    pub functions: Vec<Emitted>,
}

/// A nested `def` whose steps are being taken.
pub struct OpenClosure {
    declaration: CheckedStmtId,
    /// Whether the enclosing body builds the statement, and so holds its value.
    built: bool,
    /// Its functions so far, once its body is entered.
    pub unit: Option<OpenUnit>,
}

impl OpenClosure {
    /// The `def` at statement `declaration`, whose body is not entered.
    pub const fn new(declaration: CheckedStmtId, built: bool) -> Self {
        Self {
            declaration,
            built,
            unit: None,
        }
    }

    /// Erase what is built of it.
    pub fn erase(self, ctx: &mut Context) {
        if let Some(unit) = self.unit {
            unit.erase(ctx);
        }
    }
}

/// Replace by `replacement` through the body of each of `functions`. One it
/// fails on is refused.
pub fn replace_functions(
    ctx: &mut Context,
    replacement: &impl Replacement,
    functions: &mut [Emitted],
) {
    for (name, body) in functions {
        let Ok(op) = *body else {
            continue;
        };
        let Some(generator) = Operation::get_op::<GeneratorOp>(op, ctx) else {
            continue;
        };
        if let Err(error) = replace_generator(ctx, generator, replacement) {
            Operation::erase(op, ctx);
            *body = failed(name, error.err.to_string()).1;
        }
    }
}

impl Emitter<'_> {
    /// Enter the body of the nested `def` `open`, which takes its statements'
    /// steps one at a time.
    pub fn enter_closure(&self, ctx: &mut Context, open: &mut OpenClosure) {
        let node = analyze_node(ctx, self.checked, open.declaration);
        open.unit = Some(self.begin_closure(ctx, &node, &[]));
    }

    /// Close the nested `def` `open`, statement `node`, each of whose statements
    /// is taken: end its body, and hold its value
    /// ([`Self::closure_declaration`]).
    pub fn close_def(
        &mut self,
        ctx: &mut Context,
        open: OpenClosure,
        node: &CheckedStmt,
    ) -> Result<(), EmitError> {
        let Some(mut unit) = open.unit else {
            return self.refuse("stmt.unopened");
        };
        while unit.advance(ctx, &self.input()) {}
        let registered = self.register_closures(ctx, &[node.id]);
        match self.take_pending(node.id) {
            Some(declared) => self.end_closure(ctx, declared, unit),
            None => unit.erase(ctx),
        }
        registered?;
        if open.built {
            self.closure_declaration(ctx, node.id, node.binding)?;
        }
        Ok(())
    }

    /// Emit the lambdas that `parts`, those of a statement nothing builds,
    /// declare: one of an arm of a `comptime if` no instance takes, or of the
    /// suite of a case earlier ones cover. Upstream emits such a region before it
    /// marks it dead, so an error in a closure of one is reported.
    pub fn take_dead_parts(
        &mut self,
        ctx: &mut Context,
        parts: Vec<StmtPart>,
    ) -> Result<(), EmitError> {
        let tables = self.tables;
        for part in parts.into_iter().filter(|part| part.is_emitted()) {
            let defs = match part {
                StmtPart::Expression(id) => tables.expression_lambda_defs(ctx, id),
                StmtPart::Statement { id, .. } => (tables.nested_defs(ctx, &[id]).into_iter())
                    .map(|site| site.node)
                    .collect(),
            };
            let mark = self.closure_mark();
            let registered = self.register_closures(ctx, &defs);
            self.emit_unreached_closures(ctx, mark);
            registered?;
        }
        Ok(())
    }

    /// The closure `binding` declares, when one is in scope.
    pub fn closure(&self, binding: Option<OwnerId>) -> Option<&NestedInfo> {
        self.scope.registry.get(&binding?)
    }

    /// Emit the lambda statement `declaration` declares, where the walk
    /// reaches it, as upstream's `ClosureEmitter::emitClosure` emits it:
    /// its lifted body's generator, framed in the scope its declaration
    /// sees (the binders in scope there, then its own, and the closures
    /// registered so far), after the functions lifted for its parameters'
    /// defaults, then those of the closures it declares. A body with storage is
    /// then lifted into the storage's method ([`Self::lift_into_method`]), and
    /// the members synthesized for the storage built, which come first, its
    /// `__call__` witness right before the method ([`crate::storage_members`]).
    /// Each of these moves its references to the enclosing binders the storage
    /// declares as its own ([`Self::own_storage_binders`]). A declaration the walk
    /// reached already, or one another scope declares, emits nothing.
    pub fn emit_closure(&mut self, ctx: &mut Context, declaration: CheckedStmtId) {
        if let Some(declared) = self.take_pending(declaration) {
            self.emit_declared(ctx, declared);
        }
    }

    /// Take what the expression of node `id` declares, one a statement
    /// evaluates, before it is built: the function of each application it makes
    /// ([`crate::comptime_thunks`]), then each of its lambdas, as upstream's
    /// parser meets both where it parses the expression. A function lifted for
    /// one expression takes nothing: every other application it makes, and each
    /// lambda of its prologue, is its owner's.
    pub fn take_expression(
        &mut self,
        ctx: &mut Context,
        id: CheckedNodeId,
    ) -> Result<(), EmitError> {
        if self.lifted_for_expression() {
            return Ok(());
        }
        let tables = self.tables;
        self.thunks.take_expression(ctx, tables, id, None);
        self.emit_requests(ctx);
        let defs = self.tables.expression_lambda_defs(ctx, id);
        self.register_closures(ctx, &defs)
    }

    /// Take what statement `node` declares before it is built: what it binds at
    /// compile time, and what each expression it evaluates at once declares
    /// ([`Self::take_expression`]). The condition of an `if`, a `while`, a
    /// `guard`, or a case, and the iterable of a `for`, are taken where they are
    /// evaluated, which an earlier suite may precede, and a nested `def` by steps
    /// of its own.
    pub fn take_statement(
        &mut self,
        ctx: &mut Context,
        node: &CheckedStmt,
    ) -> Result<(), EmitError> {
        if self.lifted_for_expression() {
            return Ok(());
        }
        match &node.op {
            CheckedStmtOp::If { .. }
            | CheckedStmtOp::While { .. }
            | CheckedStmtOp::For { .. }
            | CheckedStmtOp::Guard { .. }
            | CheckedStmtOp::Match { .. }
            | CheckedStmtOp::Def(_)
            | CheckedStmtOp::Struct(_)
            | CheckedStmtOp::Trait(_) => Ok(()),
            _ => {
                let (tables, body) = (self.tables, &mut *self.body);
                body.thunks
                    .take_statement(ctx, (tables, true), node, &body.binders)
                    .map_err(|message| self.failure(message))?;
                self.emit_requests(ctx);
                let defs = self.tables.statement_lambda_defs(ctx, node);
                self.register_closures(ctx, &defs)
            }
        }
    }

    /// Where the closures registered from here on begin
    /// ([`Self::emit_unreached_closures`]).
    pub fn closure_mark(&self) -> usize {
        self.scope.registered
    }

    /// Emit each closure registered since `mark` that the walk did not reach,
    /// in declaration order, once what declares it is built: a lambda in a
    /// compile-time argument, whose expression the walk never evaluates, and
    /// one past a construct the walk refused.
    pub fn emit_unreached_closures(&mut self, ctx: &mut Context, mark: usize) {
        let pending = &mut self.scope.pending;
        let first = pending.partition_point(|(place, _)| *place < mark);
        for declared in pending.split_off(first) {
            self.emit_declared(ctx, declared);
        }
    }

    /// The declaration statement `declaration` of the closure `binding`
    /// declares, where the walk reaches it: its body emitted beside the
    /// enclosing one ([`Self::emit_closure`]), then its storage
    /// ([`Emitter::closure_storage`]) in the declaration's slot. One without
    /// storage is a function, as upstream's `constructClosure` promotes it: no
    /// sibling captures it, it makes its value at each use, and its declaration
    /// builds nothing more. One no scope declares here is refused as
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
        let Some((name, at)) = self.tables.statement(declaration).and_then(|statement| {
            let CheckedStmtOp::Def(def) = &statement.op else {
                return None;
            };
            Some((def.name.clone(), statement.location()))
        }) else {
            return self.refuse("closure.unregistered");
        };
        let Some(storage) = &info.storage else {
            return Ok(());
        };
        let value = self.closure_storage(ctx, &info, storage, &at)?;
        let slot = self.declare_binding_slot(ctx, info.binding, &name)?;
        self.type_slot(ctx, slot, storage.instance_ty.0);
        self.store_binding(ctx, slot, value, storage.instance_ty.0)
    }

    /// The closure a bracket `node` over the name `object` reads as a value
    /// (`inner[4]`), which is tested before a function constant is read.
    pub fn nested_bracket(&self, node: &CheckedExpr, object: CheckedNodeId) -> Option<NestedInfo> {
        let info = self.closure(node.binding)?;
        matches!(
            self.tables.expression(object)?.op,
            CheckedOp::Identifier(..)
        )
        .then(|| info.clone())
    }

    /// The call `node`, which `expression` evaluates, of the closure `info` by
    /// name: a direct call of its lifted body, on the storage this frame holds
    /// when the closure has one ([`Emitter::closure_receiver`]), binding its
    /// own parameters from the call's solved arguments, its `kgen.call`'s
    /// result typed `result` when given, else as the node. A closure capturing
    /// without storage is refused as `closure.captures_without_storage`.
    pub fn nested_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&ExprTree, &CheckedExpr),
        info: &NestedInfo,
        result: Option<TypeHandle>,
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
        self.refuse_call_shapes(node, result)?;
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
            },
        )
    }

    /// The value of the closure `info` read by node `node`, typed `ty`, else
    /// as the closure's function type, else as the node: the slot holding it,
    /// read by a shared borrow when its declaration made one, and through the
    /// reference a capture's slot holds, unless the compile-time `arguments` a
    /// bracket bound select an instance of its own; else a
    /// `mojito.closure_make` of its lifted body at them
    /// ([`Self::made_closure`]). A closure whose storage no frame holds is
    /// refused as `closure.storage_unheld`, and one capturing without storage
    /// as `closure.captures_without_storage`.
    pub fn closure_value(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        info: &NestedInfo,
        (arguments, ty): (Vec<PayloadTyArg>, Option<AstType>),
    ) -> Result<Value, EmitError> {
        let held = self
            .owner_slots
            .get(&info.binding)
            .copied()
            .filter(|_| arguments.is_empty() || info.storage.is_some());
        let Some(ty) = ty
            .or(match held {
                Some(_) => info.callable_ty,
                None => info.contract,
            })
            .or(node.ty)
        else {
            return self.refuse("expr.untyped");
        };
        let ty = ty.0;
        let location = node.location();
        match held {
            Some(slot) if self.runtime_aliases.contains(&slot) => {
                let Some(slot_ty) = self.slot_tys.get(&slot).copied() else {
                    return self.refuse("expr.untyped");
                };
                let value = self.referent(ctx, slot, (slot_ty, ty), &location)?;
                self.value_tys.insert(value, ty);
                Ok(value)
            }
            Some(slot) => self.borrowed_slot(ctx, slot, ty, &location),
            None if info.storage.is_some() => self.refuse("closure.storage_unheld"),
            None if !info.captures.is_empty() => self.refuse("closure.captures_without_storage"),
            None => self.made_closure(ctx, info, (arguments, ty), &location),
        }
    }

    /// The value of lambda `node`, whose hidden `def` is statement `def`,
    /// where it stands: a capturing one's storage, built in a slot of its own
    /// ([`Emitter::lambda_slot`]) and taken out of it; else its closure
    /// emitted there ([`Self::emit_closure`]), then its closure value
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
    /// `location`.
    fn made_closure(
        &mut self,
        ctx: &mut Context,
        info: &NestedInfo,
        (arguments, ty): (Vec<PayloadTyArg>, TypeHandle),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let callee = self.applied_symbol(ctx, &info.mangled, arguments)?;
        let op = ClosureMakeOp::new(ctx, callee, Vec::new(), ty).get_operation();
        let result = self.fresh(location, None);
        self.define(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// Register the closure each of `declarations` declares.
    fn register_closures(
        &mut self,
        ctx: &Context,
        declarations: &[CheckedStmtId],
    ) -> Result<(), EmitError> {
        for declaration in declarations {
            let checked = self.checked;
            (self.scope.register(ctx, checked, *declaration))
                .map_err(|message| self.failure(message))?;
        }
        Ok(())
    }

    /// Emit the functions the walk requested since it last did, which join the
    /// body's own ahead of it.
    fn emit_requests(&mut self, ctx: &mut Context) {
        let requests = self.thunks.take_requests();
        let functions = emit_thunks(ctx, &self.input(), &requests, &self.scope.registry);
        self.lifted.extend(functions);
    }

    /// The closure statement `declaration` declares and its place, when the body
    /// registered it and it is not emitted yet, which the caller now does.
    fn take_pending(&mut self, declaration: CheckedStmtId) -> Option<(usize, NestedNode)> {
        let pending = &mut self.scope.pending;
        let position = (pending.iter()).position(|(_, node)| node.node == declaration)?;
        Some(pending.remove(position))
    }

    /// Emit the closure `node` declares, the body's closure at `place`, whole
    /// ([`Self::emit_closure`]).
    fn emit_declared(&mut self, ctx: &mut Context, (place, node): (usize, NestedNode)) {
        let statements = &def_of(self.checked, node.node).body;
        let mut unit = self.begin_closure(ctx, &node, statements);
        while unit.advance(ctx, &self.input()) {}
        self.end_closure(ctx, (place, node), unit);
    }

    /// Begin the body of the closure `node`, whose steps are those of
    /// `statements` and of each it is given. The storage of one whose `def` is
    /// open has its name alone.
    fn begin_closure(
        &self,
        ctx: &mut Context,
        node: &NestedNode,
        statements: &[CheckedStmtId],
    ) -> OpenUnit {
        let def = def_of(self.checked, node.node);
        let binders = self.binders.with(ctx, &def.signature.param_list(ctx));
        let scope = ClosureScope::new(binders, &self.scope.registry);
        let stored = def.capture_list || node.storage.is_some();
        let storage = stored.then(|| closure_storage_name(&def.symbol));
        let captures = (storage.as_deref()).map(|storage| (storage, node.captures.as_slice()));
        let body = (node.node, statements);
        open_closure_body(ctx, &self.input(), body, captures, scope)
    }

    /// End the closure `node`, the body's closure at `place`, each step of whose
    /// `body` is taken.
    fn end_closure(
        &mut self,
        ctx: &mut Context,
        (place, node): (usize, NestedNode),
        mut body: OpenUnit,
    ) {
        let Some(info) = self.scope.registry.get(&node.binding).cloned() else {
            return body.erase(ctx);
        };
        let def = def_of(self.checked, node.node);
        let binders = self.binders.with(ctx, &def.signature.param_list(ctx));
        let input = self.input();
        let sites = def
            .params
            .iter()
            .enumerate()
            .map(|(index, parameter)| DefaultSite {
                checked: self.checked,
                owner: &info.mangled,
                parameter: &parameter.name,
                default: node.default(index),
                binders: &binders,
                ty: def.signature.param(index).copied(),
            });
        if info.storage.is_none() && !info.captures.is_empty() {
            body.erase(ctx);
            let mut functions = emit_defaults(ctx, &input, sites);
            let construct = refused(&info.mangled, "closure.captures_without_storage");
            functions.push((info.mangled, Err(construct)));
            self.closures.push(EmittedClosure {
                place,
                declaration: node.node,
                functions,
            });
            return;
        }
        let statement = self.tables.statement(node.node);
        let storage = info
            .storage
            .as_ref()
            .zip(statement)
            .map(|(storage, statement)| StorageReceiver {
                storage,
                captures: &info.captures,
                location: statement.location(),
            });
        let defaults = emit_defaults(ctx, &input, sites);
        let functions = if let Some(storage) = &storage {
            body.lift_into_method(ctx, &input, storage);
            let body = body.finish(ctx, &input);
            let mut functions = storage.emit_members(ctx, &input);
            functions.extend(defaults);
            functions.extend(storage.emit_call_witness(ctx, &input, def));
            functions.extend(body);
            Self::own_storage_binders(ctx, storage.storage, &mut functions);
            functions
        } else {
            body.after(defaults).finish(ctx, &input)
        };
        self.closures.push(EmittedClosure {
            place,
            declaration: node.node,
            functions,
        });
    }

    /// Move the enclosing binders and the captured origins `storage` declares
    /// as its own in each of `functions`, those emitted under it, as
    /// upstream's `liftClosure` replaces them: every reference in a value's
    /// type or an op's attribute, and one to a parameter such a binder
    /// types. The storages declared in its method moved theirs already.
    fn own_storage_binders(ctx: &mut Context, storage: &ClosureStorage, functions: &mut [Emitted]) {
        let replacement = StorageReplacement::lifting(ctx, storage);
        replace_functions(ctx, &replacement, functions);
    }
}
