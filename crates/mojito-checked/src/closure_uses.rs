//! The lift of each closure a body declares, and the enclosing binders it
//! names.
//!
//! Upstream's `usesFromAbove` collects the values a closure uses from above
//! after its body is emitted: `emitClosureInstance` applies the closure's
//! storage struct to them, and `liftClosure` declares them as the struct's
//! own parameters.
//!
//! [`ClosureLift`] lifts the closures of a body a statement at a time, over the
//! checked tables and declaration sites before a [`CheckedProgram`] holds them,
//! and records what it collects on each storage
//! ([`CheckedClosureStorage::uses`]). It names each nested
//! declaration and storage struct as it goes ([`CheckedDef::symbol`],
//! [`CheckedClosureStorage::name`]) by its enclosing path and its own symbol, as
//! upstream's `getNestedSymbolPath` names a lifted closure where it lifts it.
//! Then, as `liftClosure` replaces every use of a nested op's symbol, it
//! renames each reference the check made to a capture-free nested body
//! ([`mojito_symbol::symbol::nested_check_name`]) to the lifted symbol
//! applied to the binders its lowered generator closes over, types each
//! closure by its storage struct, and points each call through one at the
//! struct's `__call__`. Only the body declaring a closure names it, so that
//! body's nodes and its nested `def`s' sites are all it rewrites.

use crate::ast_type::{AstType, TableParams};
use crate::checked::{
    AnnotationSite, CheckedClosureStorage, CheckedClosureUses, CheckedDef, CheckedNodeId,
    CheckedOp, CheckedParamArg, CheckedProgram, CheckedStmt, CheckedStmtId, CheckedStmtOp,
    CheckedTables, ComptimeIteration, GenericSite, Rewrite, RewriteTypes, SiteTypes, WalkResult,
    Walked,
};
use crate::unit::LoweringUnit;
use mojito_ast::call::CompileTimeParam;

use mojito_common::owner::OwnerId;
use mojito_dialect::attr_type_replacer::Replacement;
use mojito_dialect::declaration::TraitDeclaration;
use mojito_dialect::kgen::declared_params::{DeclaredParam, DeclaredParams, named_in};
use mojito_dialect::kgen::param::PayloadBinder;
use mojito_dialect::kgen::param::binder::{ParamId, ParamRef};
use mojito_dialect::kgen::param::callable::FuncSymbolAttr;
use mojito_dialect::kgen::param::error::ParamError;
use mojito_dialect::kgen::param::type_value::as_type;
use mojito_dialect::kgen::param::{self, ParamKey};
use mojito_dialect::kgen::param_list::{ParamList, Parameter};
use mojito_dialect::kgen::parameter_replacer::{
    ParameterReplacer, Replaced, Replacing, ScopedBinder,
};
use mojito_dialect::kgen::pog::{ArgDefaultKey, ConstraintKey};
use mojito_dialect::kgen::types::GeneratorType;
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::types::StructType;
use mojito_dialect::types::{PayloadTyArg, dyn_cast};
use pliron::context::Context;
use pliron::r#type::TypeHandle;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// A declaration one lexical scope makes ([`CheckedTables::nested_defs`]):
/// its statement node, and the `comptime for` statements of that scope
/// enclosing it, outermost first.
pub struct NestedDefSite {
    pub node: CheckedStmtId,
    pub loops: Vec<CheckedStmtId>,
}

impl NestedDefSite {
    /// The declarations at `nodes`, each inside `loops`.
    fn list(nodes: Vec<CheckedStmtId>, loops: &[CheckedStmtId]) -> Vec<Self> {
        (nodes.into_iter())
            .map(|node| Self {
                node,
                loops: loops.to_vec(),
            })
            .collect()
    }

    /// The index of each `comptime for` loop around the declaration, outermost
    /// first: the binders of the regions it is declared in.
    pub fn loop_indices(&self, ctx: &Context, tables: &CheckedTables) -> Vec<LoopIndex> {
        (self.loops.iter())
            .filter_map(|id| LoopIndex::of_loop(ctx, tables.statement(*id)?))
            .collect()
    }
}

/// A `comptime for` index in scope: the binder the check recorded on the
/// loop's iterable, of its iterator's type, and the loop variable's checked
/// binding.
#[derive(Debug, Clone)]
pub struct LoopIndex {
    pub binder: ParamRef,
    pub ty: AstType,
    pub binding: Option<OwnerId>,
}

impl LoopIndex {
    /// The index of a loop the check recorded `iteration` on, its variable
    /// checked as `binding`.
    pub fn of(ctx: &Context, iteration: &ComptimeIteration, binding: Option<OwnerId>) -> Self {
        Self {
            binder: iteration.binder.clone(),
            ty: AstType(iteration.initial.key().ty(ctx)),
            binding,
        }
    }

    /// The index `statement` binds, as its body sees it; `None` for a statement
    /// that is no `comptime for`, or one the check recorded no iteration on.
    pub fn of_loop(ctx: &Context, statement: &CheckedStmt) -> Option<Self> {
        let CheckedStmtOp::ComptimeFor {
            iteration: Some(iteration),
            ..
        } = &statement.op
        else {
            return None;
        };
        Some(Self::of(ctx, iteration, statement.binding))
    }

    /// The loops `indices`, outermost first, each a value parameter of a body
    /// in them.
    pub fn list(ctx: &Context, indices: &[Self]) -> ParamList {
        let mut list = ParamList::new(ctx);
        for index in indices {
            list.declare(Parameter::of_value(&index.binder, index.ty.0));
        }
        list
    }
}

impl CheckedTables {
    /// The declarations of one lexical function scope, whose statement
    /// nodes are `ids`: those in its body, its control-flow blocks, and its
    /// kept compile-time regions, and the hidden `def` of each lambda among
    /// their statements' own expressions, without descending into another
    /// declaration's body.
    pub fn nested_defs(&self, ctx: &Context, ids: &[CheckedStmtId]) -> Vec<NestedDefSite> {
        let mut sites = Vec::new();
        self.find_nested_defs(ctx, ids, &mut Vec::new(), &mut sites, &mut Vec::new());
        sites
    }

    /// The hidden `def` of each lambda among the expressions statement
    /// `statement` evaluates itself, which its scope declares
    /// ([`Self::expression_lambda_defs`]).
    pub fn statement_lambda_defs(
        &self,
        ctx: &Context,
        statement: &CheckedStmt,
    ) -> Vec<CheckedStmtId> {
        (statement_lambda_operands(&statement.op).into_iter())
            .flat_map(|expression| self.expression_lambda_defs(ctx, expression))
            .collect()
    }

    /// The hidden `def` of each lambda in `expression` its scope declares:
    /// a lambda inside a lambda is the inner scope's, and one inside an
    /// expression the check lifted to a function of its own
    /// ([`Self::lifted_function`]) is that function's.
    pub fn expression_lambda_defs(
        &self,
        ctx: &Context,
        expression: CheckedNodeId,
    ) -> Vec<CheckedStmtId> {
        if self.lifted_function(ctx, expression).is_some() {
            return Vec::new();
        }
        self.lifted_lambda_defs(ctx, expression)
    }

    /// The hidden `def` of each lambda the function returning `expression`
    /// declares, a function the check lifted it to or an evaluated
    /// default's: those of [`Self::expression_lambda_defs`], and those of
    /// the expression itself when the check lifted it.
    pub fn lifted_lambda_defs(
        &self,
        ctx: &Context,
        expression: CheckedNodeId,
    ) -> Vec<CheckedStmtId> {
        let mut defs = Vec::new();
        self.walk_expression(expression, &mut |walked| match walked {
            Walked::Expression(crate::checked::CheckedExpr {
                op: CheckedOp::Lambda { def },
                ..
            }) => {
                defs.push(*def);
                WalkResult::SkipBodies
            }
            Walked::Expression(node)
                if node.id != expression && self.lifted_function(ctx, node.id).is_some() =>
            {
                WalkResult::Skip
            }
            _ => WalkResult::Advance,
        });
        defs
    }

    /// The function the parameter constant of node `expression` applies
    /// when the check lifted its operand to it, as upstream lifts a
    /// compile-time expression its interpreter evaluates
    /// ([`CheckedOp::ParamConstant`]'s `lifted`): one lifted from a body
    /// (`$comptime$<function>$c<k>`) or a module constant's initializer
    /// (`$comptime$<constant>$module`). `None` for any other expression,
    /// including a call of an evaluated default, which names the default's
    /// own function.
    pub fn lifted_function<'c>(
        &self,
        ctx: &'c Context,
        expression: CheckedNodeId,
    ) -> Option<&'c str> {
        let (function, _) = lifted_application(self.expression(expression)?)?.application(ctx)?;
        matches!(
            mojito_symbol::symbol::lifted_owner(function),
            Some(
                mojito_symbol::symbol::LiftedOwner::Constant(_)
                    | mojito_symbol::symbol::LiftedOwner::Numbered(_)
            )
        )
        .then_some(function)
    }

    /// Name the declaration at `id` as `lifted` says: its symbol, and its
    /// storage's name and uses.
    fn set_lifted(&mut self, id: CheckedStmtId, lifted: Lifted) {
        if let Some(CheckedStmt {
            op: CheckedStmtOp::Def(def),
            ..
        }) = self.statements.get_mut(id.0 as usize)
        {
            if let Some(storage) = &mut def.storage {
                storage.name = mojito_symbol::symbol::closure_storage_name(&lifted.symbol);
                storage.uses = lifted.uses;
            }
            def.symbol = lifted.symbol;
        }
    }

    /// Find the declarations of the scope whose statement nodes are `ids`
    /// ([`Self::nested_defs`]) into `out`, and the expressions of its
    /// statements the check lifted to functions of their own into
    /// `lifted`, each with the `comptime for` loops around it.
    fn find_nested_defs(
        &self,
        ctx: &Context,
        ids: &[CheckedStmtId],
        loops: &mut Vec<CheckedStmtId>,
        out: &mut Vec<NestedDefSite>,
        lifted: &mut Vec<LiftedSite>,
    ) {
        for id in self.live_statements(ctx, ids) {
            let node = self
                .statement(*id)
                .expect("a body statement id names a node of its tables");
            // Lambda expressions anywhere in this statement's own expressions
            // (conditions, iterables, values, arguments) declare hidden nested
            // definitions in this scope, but for those in an expression the
            // check lifted, which its function declares.
            out.extend(NestedDefSite::list(
                self.statement_lambda_defs(ctx, node),
                loops,
            ));
            for expression in statement_lambda_operands(&node.op) {
                self.find_lifted(ctx, expression, loops, lifted);
            }
            let bodies = match &node.op {
                CheckedStmtOp::Def(_) => {
                    out.push(NestedDefSite {
                        node: *id,
                        loops: loops.clone(),
                    });
                    continue;
                }
                CheckedStmtOp::If { .. }
                | CheckedStmtOp::Guard { .. }
                | CheckedStmtOp::ComptimeIf { .. }
                | CheckedStmtOp::While { .. }
                | CheckedStmtOp::For { .. }
                | CheckedStmtOp::ComptimeFor { .. }
                | CheckedStmtOp::Match { .. }
                | CheckedStmtOp::ComptimeMatch { .. }
                | CheckedStmtOp::Scope(_)
                | CheckedStmtOp::Try { .. } => node.op.bodies(),
                _ => continue,
            };
            let region = matches!(node.op, CheckedStmtOp::ComptimeFor { .. });
            if region {
                loops.push(*id);
            }
            for ids in bodies {
                self.find_nested_defs(ctx, ids, loops, out, lifted);
            }
            if region {
                loops.pop();
            }
        }
    }

    /// Find the expressions under `expression`, one a statement inside `loops`
    /// evaluates, the check lifted to functions of their own into `lifted`.
    fn find_lifted(
        &self,
        ctx: &Context,
        expression: CheckedNodeId,
        loops: &[CheckedStmtId],
        lifted: &mut Vec<LiftedSite>,
    ) {
        self.walk_expression(expression, &mut |walked| match walked {
            Walked::Expression(expression) => match self.lifted_function(ctx, expression.id) {
                Some(function) => {
                    lifted.push(LiftedSite {
                        node: expression.id,
                        function: function.to_string(),
                        loops: loops.to_vec(),
                    });
                    WalkResult::Skip
                }
                None => WalkResult::SkipBodies,
            },
            Walked::Statement(_) => WalkResult::SkipBodies,
        });
    }

    /// The `def` of the declaration at statement node `id`.
    fn def(&self, id: CheckedStmtId) -> Option<&CheckedDef> {
        match &self.statement(id)?.op {
            CheckedStmtOp::Def(def) => Some(def),
            _ => None,
        }
    }
}

/// The lift of the closures of a checked module, a statement of a body at a
/// time, as upstream's `emitClosureInstance` and `ClosureEmitter::emitClosure`
/// lift a closure where its own declaration resolves.
///
/// Each nested declaration is named by its path ([`CheckedDef::symbol`]): the
/// path of the body declaring it, then its own signature-qualified symbol. That
/// body is a function, a parameter default's lifted function for a lambda in
/// it, or the function a compile-time expression is lifted to for a lambda in
/// that ([`CheckedTables::lifted_function`]). A closure's storage is named by
/// its source name under the same path, and what the closure nests by the
/// closure's own path. No name depends on what follows a declaration.
///
/// Each closure storage records the enclosing binders its closure names
/// ([`CheckedClosureStorage::uses`]). A closure's scope is its body's, with the
/// indices of the `comptime for` loops around it and the parameters of each
/// declaration it is nested in.
///
/// Each reference to a capture-free nested body by its check-time symbol then
/// becomes the lifted one, each closure's type its storage struct applied to
/// its uses, and each call through a closure selects that struct's `__call__`.
/// Only what follows a closure names it, so a part's nodes are rewritten as it
/// is taken. A declaration no lowering reaches keeps its check-time symbol, and
/// a closure whose storage names no uses keeps its type.
///
/// It reads and rewrites the sealed `tables` and the `sites` they were sealed
/// with, whose types are nodes of `ctx`. What it knows of a body between two of
/// its statements is a [`BodyLift`].
pub struct ClosureLift<'a> {
    ctx: &'a Context,
    tables: &'a mut CheckedTables,
    sites: SiteTypes<'a>,
}

impl<'a> ClosureLift<'a> {
    pub const fn new(
        ctx: &'a Context,
        tables: &'a mut CheckedTables,
        sites: SiteTypes<'a>,
    ) -> Self {
        Self { ctx, tables, sites }
    }

    /// Open the body of `unit`, whose declaration is sealed, and lift the
    /// lambdas of its parameters' defaults, each default's a scope of its own.
    /// `None` for a member the struct synthesizes.
    ///
    /// # Errors
    ///
    /// A closure whose uses cannot be collected, which names it.
    pub fn open_body(&mut self, unit: LoweringUnit<'_>) -> Result<Option<BodyLift>, String> {
        let Some((mut body, defaults)) = BodyLift::of(self.ctx, self.tables, &self.sites, unit)
        else {
            return Ok(None);
        };
        for (parameter, default) in defaults {
            let sites = NestedDefSite::list(self.tables.lifted_lambda_defs(self.ctx, default), &[]);
            let name = mojito_symbol::symbol::lifted_default_name(&body.frame().path, &parameter);
            let scope = body.frame().scope.clone();
            let found = self.collect(&mut body, |collector, _| {
                collector.scope(sites, &name, &scope, &mut HashMap::new())
            })?;
            let nodes = Nodes::under(self.tables, &[], &[default]);
            self.settle(&mut body, found, &nodes);
        }
        Ok(Some(body))
    }

    /// Lift the closures of statement `id`, one that is no compound statement,
    /// unless it is dead (`live`), and rewrite its nodes.
    ///
    /// # Errors
    ///
    /// As [`Self::open_body`].
    pub fn statement(
        &mut self,
        body: &mut BodyLift,
        id: CheckedStmtId,
        live: bool,
    ) -> Result<(), String> {
        self.part(body, &[id], &[], live)
    }

    /// Open the compound statement `statement`, none of whose parts is lifted:
    /// what follows calls through what it binds.
    pub fn open(&self, body: &mut BodyLift, statement: &CheckedStmt) {
        body.bindings.extend(self.binding(statement));
    }

    /// Enter the body of the nested `def` `def`, whose header is lifted in the
    /// body around it.
    pub fn enter_def(&self, body: &mut BodyLift, id: CheckedStmtId, def: &CheckedDef) {
        body.enter(self.ctx, id, def);
    }

    /// Lift the nested `def` at statement `id`, the innermost open one, whose
    /// node is closed: collect what it uses, register it in the body around it,
    /// name the references its own body withheld ([`LiftFrame::withheld`]), and
    /// lift the lambdas of its parameters' defaults. What is answered names those
    /// references in what was declared while it was open.
    ///
    /// # Errors
    ///
    /// As [`Self::open_body`].
    pub fn close_def(
        &mut self,
        body: &mut BodyLift,
        id: CheckedStmtId,
        live: bool,
    ) -> Result<LiftedReferences, String> {
        let inner = body.open.pop().ok_or("no nested `def` is open")?;
        let Some(def) = self.tables.def(id).filter(|_| live) else {
            self.part(body, &[id], &[], false)?;
            return Ok(LiftedReferences::default());
        };
        let around = body.frame();
        let (path, scope) = (around.path.clone(), around.scope.clone());
        let site = (def, around.loop_indices(), id);
        let defaults = defaults(&def.params);
        let mut named = LiftedReferences::default();
        let found = self.collect(body, |collector, registry| {
            let declared = collector.declare(&site, &path, &scope, registry)?;
            let enclosing = scope.with_loops(collector.ctx, &site.1);
            let enclosing = enclosing.within(collector.ctx, &declared);
            for WithheldReference {
                name,
                symbol,
                scope,
            } in inner.withheld
            {
                collector.refer(&name, &symbol, scope.closed_in(&enclosing));
                if let Some(reference) = collector.references.get(&name) {
                    named.0.insert(name, reference.clone());
                }
            }
            let own = enclosing.with(collector.ctx, &def.signature.param_list(collector.ctx));
            collector.defaults(&defaults, &declared.body, &own)
        })?;
        let nodes = if named.is_empty() {
            let values: Vec<CheckedNodeId> = defaults.iter().map(|(_, value)| *value).collect();
            let mut nodes = Nodes::under(self.tables, &[], &values);
            nodes.statements.push(id);
            nodes
        } else {
            Nodes::under(self.tables, &[id], &[])
        };
        self.settle(body, found, &nodes);
        Ok(named)
    }

    /// Lift the closures of expression `id` of the open statement `statement`,
    /// unless it is dead (`live`), and rewrite its nodes. Past its iterable, a
    /// `comptime for` has entered its loop, whose index its suite's closures may
    /// name, and its iteration may name the iterable's closures.
    ///
    /// # Errors
    ///
    /// As [`Self::open_body`].
    pub fn expression(
        &mut self,
        body: &mut BodyLift,
        statement: &mut CheckedStmt,
        id: CheckedNodeId,
        live: bool,
    ) -> Result<(), String> {
        // The lambdas of a `def`'s defaults are lifted as it closes.
        let lifts = live && !matches!(statement.op, CheckedStmtOp::Def(_));
        let lifted = self.part(body, &[], &[id], lifts);
        if matches!(statement.op, CheckedStmtOp::ComptimeFor { .. }) {
            self.rewrite_statement(body, statement);
            body.frame_mut()
                .loops
                .push(LoopIndex::of_loop(self.ctx, statement));
        }
        lifted
    }

    /// Rewrite the own node of the open statement `statement`, each of whose
    /// parts is lifted.
    pub fn close(&self, body: &mut BodyLift, statement: &mut CheckedStmt) {
        self.rewrite_statement(body, statement);
        if matches!(statement.op, CheckedStmtOp::ComptimeFor { .. }) {
            body.frame_mut().loops.pop();
        }
    }

    /// Lift the closures of `statements` and `expressions`, one part of a body,
    /// unless it is dead (`live`), and rewrite its nodes.
    fn part(
        &mut self,
        body: &mut BodyLift,
        statements: &[CheckedStmtId],
        expressions: &[CheckedNodeId],
        live: bool,
    ) -> Result<(), String> {
        let found = if live {
            self.find(body, statements, expressions)?
        } else {
            Vec::new()
        };
        if found.is_empty() && body.references.is_empty() && body.storages.is_empty() {
            return Ok(());
        }
        let nodes = Nodes::under(self.tables, statements, expressions);
        self.settle(body, found, &nodes);
        Ok(())
    }

    /// The closures `statements` and `expressions` declare, in the scope of
    /// `body` and the loops entered.
    fn find(
        &self,
        body: &mut BodyLift,
        statements: &[CheckedStmtId],
        expressions: &[CheckedNodeId],
    ) -> Result<Vec<(CheckedStmtId, Lifted)>, String> {
        let (ctx, tables) = (self.ctx, &*self.tables);
        let (mut sites, mut lifted) = (Vec::new(), Vec::new());
        tables.find_nested_defs(ctx, statements, &mut Vec::new(), &mut sites, &mut lifted);
        for expression in expressions {
            let defs = tables.expression_lambda_defs(ctx, *expression);
            sites.extend(NestedDefSite::list(defs, &[]));
            tables.find_lifted(ctx, *expression, &[], &mut lifted);
        }
        if sites.is_empty() && lifted.is_empty() {
            return Ok(Vec::new());
        }
        let loops = body.frame().loop_indices();
        let scope = body.frame().scope.with_loops(ctx, &loops);
        let symbol = body.frame().path.clone();
        self.collect(body, |collector, registry| {
            collector.scope(sites, &symbol, &scope, registry)?;
            collector.lifted(lifted, &scope)
        })
    }

    /// What `take` collects, over the closures `body` has registered.
    fn collect(
        &self,
        body: &mut BodyLift,
        take: impl FnOnce(&mut Collector<'_>, &mut HashMap<OwnerId, AstType>) -> Result<(), String>,
    ) -> Result<Vec<(CheckedStmtId, Lifted)>, String> {
        let mut collector = Collector {
            ctx: self.ctx,
            tables: self.tables,
            found: Vec::new(),
            references: std::mem::take(&mut body.references),
            withheld: Vec::new(),
        };
        let taken = take(&mut collector, &mut body.frame_mut().registry);
        body.references = collector.references;
        let withheld = collector.withheld;
        if let Some(closure) = body.open.iter_mut().rev().find(|frame| frame.storage) {
            closure.withheld.extend(withheld);
        }
        taken.map(|()| collector.found)
    }

    /// Name each closure of `found`, and rewrite `nodes`, those of the part it
    /// was found in.
    fn settle(&mut self, body: &mut BodyLift, found: Vec<(CheckedStmtId, Lifted)>, nodes: &Nodes) {
        let ctx = self.ctx;
        let closures: Vec<CheckedStmtId> = found.iter().map(|(id, _)| *id).collect();
        for (id, lifted) in found {
            self.tables.set_lifted(id, lifted);
        }
        self.rewrite(
            nodes,
            &mut Replacing::new(ctx, &NestedReferences(&body.references)),
        );
        body.storages.extend(self.storage_types(&closures));
        if body.storages.is_empty() {
            return;
        }
        body.bindings.extend(
            (nodes.statements.iter())
                .filter_map(|id| self.tables.statement(*id))
                .filter_map(|statement| self.binding(statement)),
        );
        for (id, target) in self.storage_calls(nodes, body) {
            let node = &mut self.tables.expressions[id.0 as usize];
            if let Some(selected) = node.op.callee_slot() {
                selected.get_or_insert_default().retarget(&target);
            }
        }
        self.rewrite(
            nodes,
            &mut Replacing::new(ctx, &ClosureStorageTypes(&body.storages)),
        );
    }

    /// Rewrite the types the own node of `statement`, no declaration, holds: the
    /// closures lifted so far have their names.
    pub fn rewrite_statement(&self, body: &BodyLift, statement: &mut CheckedStmt) {
        if let CheckedStmtOp::Def(def) = &mut statement.op {
            let mut open = body.open.iter().filter_map(|frame| frame.declares.as_ref());
            if let Some((_, symbol)) = open.find(|(id, _)| *id == statement.id) {
                def.symbol.clone_from(symbol);
            }
        }
        if !body.references.is_empty() {
            statement.rewrite_types(&mut Replacing::new(
                self.ctx,
                &NestedReferences(&body.references),
            ));
        }
        if !body.storages.is_empty() {
            statement.rewrite_types(&mut Replacing::new(
                self.ctx,
                &ClosureStorageTypes(&body.storages),
            ));
        }
    }

    /// What `statement` binds, with its type: its own, or a `def`'s function
    /// type.
    fn binding(&self, statement: &CheckedStmt) -> Option<(OwnerId, AstType)> {
        let ty = statement.binding_ty.or_else(|| match statement.op {
            CheckedStmtOp::Def(_) => self.function_type(statement),
            _ => None,
        })?;
        Some((statement.binding?, ty))
    }

    /// The checked type of the `def` at `statement`.
    fn function_type(&self, statement: &CheckedStmt) -> Option<AstType> {
        let site = AnnotationSite::of_function(statement);
        self.sites.checked_types.get(&site).copied()
    }

    /// The storage struct of each of `closures` whose storage names its uses,
    /// by the nested storage struct its checked type names.
    fn storage_types(&self, closures: &[CheckedStmtId]) -> HashMap<String, LiftedStorage> {
        closures
            .iter()
            .filter_map(|id| {
                let statement = self.tables.statement(*id)?;
                let CheckedStmtOp::Def(def) = &statement.op else {
                    return None;
                };
                let storage = def.storage.as_ref()?;
                let uses = storage.uses.as_ref()?;
                let nested = nested_storage(self.ctx, self.function_type(statement)?)?;
                let lifted = LiftedStorage {
                    name: storage.name.clone(),
                    arguments: own_arguments(self.ctx, uses.binders),
                };
                Some((nested, lifted))
            })
            .collect()
    }

    /// Each call among `nodes` through a closure one of `body`'s storages
    /// types, with the `__call__` of its storage: a call naming a binding the
    /// closure types, invoking an expression it types, or naming the `__call__`
    /// method of an expression it types, at explicit compile-time parameters or
    /// not.
    fn storage_calls(&self, nodes: &Nodes, body: &BodyLift) -> Vec<(CheckedNodeId, String)> {
        let (ctx, tables) = (self.ctx, &*self.tables);
        (nodes.expressions.iter())
            .filter_map(|id| {
                let node = tables.expression(*id)?;
                let callee = match &node.op {
                    CheckedOp::Call { .. } => *body.bindings.get(&node.binding?)?,
                    CheckedOp::MethodCall { object, method, .. } if method == "__call__" => {
                        tables.expression(*object)?.ty?
                    }
                    CheckedOp::Invoke { callee, .. } => {
                        let called = tables.method_receiver(&node.op).unwrap_or(*callee);
                        tables.expression(called)?.ty?
                    }
                    _ => return None,
                };
                let name = &body.storages.get(&nested_storage(ctx, callee)?)?.name;
                Some((
                    node.id,
                    mojito_symbol::symbol::qualified_method_symbol(name, "__call__", None),
                ))
            })
            .collect()
    }

    /// Rebuild through `rewrite` every type `nodes` hold, and every type the
    /// sites of each `def` among them hold.
    fn rewrite(&mut self, nodes: &Nodes, rewrite: &mut dyn Rewrite) {
        for id in &nodes.expressions {
            self.tables.expressions[id.0 as usize].rewrite_types(rewrite);
        }
        for id in &nodes.statements {
            let statement = &mut self.tables.statements[id.0 as usize];
            statement.rewrite_types(rewrite);
            self.sites.rewrite_function(statement, rewrite);
        }
    }
}

/// The references to what a closure nests that its close names
/// ([`ClosureLift::close_def`]): each kept its check-time name in what was
/// declared while the closure was open.
#[derive(Debug, Default)]
pub struct LiftedReferences(HashMap<String, NestedReference>);

impl LiftedReferences {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `ty` with each of them named.
    pub fn ty(&self, ctx: &Context, ty: TypeHandle) -> TypeHandle {
        (Replacing::new(ctx, &self.rewrite()).ty(ty)).unwrap_or(ty)
    }

    /// The `where` clause `clause` with each of them named.
    pub fn constraint(&self, ctx: &Context, clause: ConstraintKey) -> ConstraintKey {
        (Replacing::new(ctx, &self.rewrite()).constraint(clause)).unwrap_or(clause)
    }

    /// The parameter default `default` with each of them named.
    pub fn argument_default(&self, ctx: &Context, default: ArgDefaultKey) -> ArgDefaultKey {
        (Replacing::new(ctx, &self.rewrite()).argument_default(default)).unwrap_or(default)
    }

    const fn rewrite(&self) -> NestedReferences<'_> {
        NestedReferences(&self.0)
    }
}

impl Replacement for LiftedReferences {
    fn ty(&self, ctx: &Context, ty: TypeHandle) -> Result<TypeHandle, ParamError> {
        Replacing::new(ctx, &self.rewrite()).ty(ty)
    }

    fn param(&self, ctx: &Context, key: ParamKey) -> Result<ParamKey, ParamError> {
        Replacing::new(ctx, &self.rewrite()).param(key)
    }

    /// An op declares no parameter of a nested `def`.
    fn binder(&self, _: &Context, _: &PayloadBinder) -> Option<PayloadBinder> {
        None
    }

    fn ty_arg(&self, ctx: &Context, argument: &PayloadTyArg) -> Result<PayloadTyArg, ParamError> {
        Replacing::new(ctx, &self.rewrite()).ty_arg(argument)
    }

    /// The function with each of them named in its arguments too. Its signature
    /// is its declaration's.
    fn callee(
        &self,
        ctx: &Context,
        callee: &FuncSymbolAttr,
    ) -> Result<Option<FuncSymbolAttr>, ParamError> {
        let rewrite = self.rewrite();
        let mut walk = Replacing::new(ctx, &rewrite);
        let (symbol, arguments) = rewrite
            .try_replace_symbol(&mut walk, &callee.symbol, &callee.arguments)?
            .unwrap_or_else(|| (callee.symbol.clone(), callee.arguments.clone()));
        let arguments = (arguments.iter())
            .map(|argument| walk.ty_arg(argument))
            .collect::<Result<_, _>>()?;
        Ok(Some(FuncSymbolAttr {
            symbol,
            arguments,
            signature: callee.signature,
        }))
    }

    fn contract(&self, ctx: &Context, generator: &GeneratorType) -> Option<GeneratorType> {
        (Replacing::new(ctx, &self.rewrite()).signature(generator)).ok()
    }
}

impl CheckedProgram {
    /// The names the check gave lifted closures before their lift
    /// ([`mojito_symbol::symbol::nested_closure_storage_name`],
    /// [`mojito_symbol::symbol::nested_check_name`]) that the program still
    /// holds. None once each body is lifted, as only the body declaring a
    /// closure names it. A declaration no lowering reaches is not lifted and
    /// keeps its name, and the own symbol `symbols` records for it.
    pub(crate) fn unlifted_names(
        &self,
        ctx: &Context,
        symbols: &HashMap<GenericSite, String>,
    ) -> Vec<String> {
        fn read<'t, T: RewriteTypes + Clone + 't>(
            walk: &mut dyn Rewrite,
            held: impl IntoIterator<Item = &'t T>,
        ) {
            for held in held {
                held.clone().rewrite_types(walk);
            }
        }
        let met = CheckTimeNames::default();
        let mut walk = Replacing::new(ctx, &met);
        read(&mut walk, &self.tables().expressions);
        read(&mut walk, &self.tables().statements);
        read(&mut walk, self.checked_types().values());
        read(&mut walk, self.generic_parameters().values());
        read(&mut walk, self.declaration_effects().values());
        read(&mut walk, self.default_wrappers());
        read(&mut walk, [self.conformances()]);
        let met = met.0.into_inner();
        (self.tables().statements.iter())
            .filter_map(|statement| match &statement.op {
                CheckedStmtOp::Def(def) => Some((statement, def)),
                _ => None,
            })
            .flat_map(|(statement, def)| {
                let syntax = statement.syntax_id;
                let storage = def.storage.as_ref();
                let typed = storage.is_some_and(|storage| storage.uses.is_some());
                let own = symbols.get(&GenericSite::Function {
                    module: statement.module.clone(),
                    declaration: statement.span,
                    syntax,
                });
                let named = def.symbol != *own.unwrap_or(&def.name);
                [
                    typed.then(|| mojito_symbol::symbol::nested_closure_storage_name(syntax)),
                    named.then(|| mojito_symbol::symbol::nested_check_name(syntax)),
                ]
            })
            .flatten()
            .filter(|name| met.contains(name))
            .collect()
    }
}

/// The nodes of one part of a body, in source preorder, those of every
/// declaration nested in it among them.
struct Nodes {
    expressions: Vec<CheckedNodeId>,
    statements: Vec<CheckedStmtId>,
}

impl Nodes {
    /// Every node a walk of `statements`, then of `expressions`, reaches.
    fn under(
        tables: &CheckedTables,
        statements: &[CheckedStmtId],
        expressions: &[CheckedNodeId],
    ) -> Self {
        let mut nodes = Self {
            expressions: Vec::new(),
            statements: Vec::new(),
        };
        let mut visit = |walked: Walked<'_>| {
            match walked {
                Walked::Expression(node) => nodes.expressions.push(node.id),
                Walked::Statement(node) => nodes.statements.push(node.id),
            }
            WalkResult::Advance
        };
        tables.walk(statements, &mut visit);
        for expression in expressions {
            tables.walk_expression(*expression, &mut visit);
        }
        nodes
    }
}

/// What the lift of one body knows between two of its statements.
#[derive(Debug)]
pub struct BodyLift {
    own: LiftFrame,
    /// Each open nested `def`'s, outermost first.
    open: Vec<LiftFrame>,
    /// The lifted reference to each capture-free nested body, by its
    /// check-time symbol ([`mojito_symbol::symbol::nested_check_name`]).
    references: HashMap<String, NestedReference>,
    /// Each storage struct, by the check-time name of it.
    storages: HashMap<String, LiftedStorage>,
    /// The checked type of each binding its statements made, before the lift
    /// rewrote it.
    bindings: HashMap<OwnerId, AstType>,
}

impl BodyLift {
    /// The lift of the module initializer.
    pub fn initializer(ctx: &Context) -> Self {
        Self::new(
            mojito_symbol::symbol::MODULE_INITIALIZER.to_string(),
            BinderScope::new(ctx),
        )
    }

    /// The frame of the innermost open `def`, or of the body itself.
    fn frame(&self) -> &LiftFrame {
        self.open.last().unwrap_or(&self.own)
    }

    fn frame_mut(&mut self) -> &mut LiftFrame {
        self.open.last_mut().unwrap_or(&mut self.own)
    }

    /// Enter the body of the nested `def` `def`, the next statement of this one.
    /// A closure's storage declares the binders the closure is found to name, so
    /// until it closes they do not lead its scope.
    fn enter(&mut self, ctx: &Context, id: CheckedStmtId, def: &CheckedDef) {
        let around = self.frame();
        let path = mojito_symbol::symbol::nested_lifted_name(&around.path, &def.symbol);
        let mut scope = around.scope.with_loops(ctx, &around.loop_indices());
        let storage = def.capture_list;
        let symbol = if storage {
            scope = scope.applying(ctx, &ParamList::new(ctx));
            scope.open = true;
            mojito_symbol::symbol::nested_lifted_name(&around.path, &def.name)
        } else {
            path.clone()
        };
        let registry = around.registry.clone();
        let scope = scope.with(ctx, &def.signature.param_list(ctx));
        self.open.push(LiftFrame {
            storage,
            registry,
            declares: Some((id, symbol)),
            ..LiftFrame::new(path, scope)
        });
    }

    fn new(symbol: String, scope: BinderScope) -> Self {
        Self {
            own: LiftFrame::new(symbol, scope),
            open: Vec::new(),
            references: HashMap::new(),
            storages: HashMap::new(),
            bindings: HashMap::new(),
        }
    }

    /// The lift of the body of `unit`, and its parameters' defaults by name;
    /// `None` for a member the struct synthesizes, or a unit naming no
    /// declaration of `tables`.
    fn of(
        ctx: &Context,
        tables: &CheckedTables,
        sites: &SiteTypes<'_>,
        unit: LoweringUnit<'_>,
    ) -> Option<(Self, Vec<(String, CheckedNodeId)>)> {
        let outside = BinderScope::new(ctx);
        let in_struct = |module: &Option<String>, declaration: &str| {
            let list = sites.generic_parameters.get(&GenericSite::Struct {
                module: module.clone(),
                declaration: declaration.to_string(),
            });
            outside.with(ctx, &TableParams::of_recorded(ctx, list.copied()).list(ctx))
        };
        let (symbol, scope, defaults) = match unit {
            LoweringUnit::Function { root } => {
                let def = tables.def(root)?;
                (
                    def.symbol.clone(),
                    outside.with(ctx, &def.signature.param_list(ctx)),
                    defaults(&def.params),
                )
            }
            LoweringUnit::Method { root, member, .. } => {
                let node = tables.statement(root)?;
                let CheckedStmtOp::Struct(declaration) = &node.op else {
                    return None;
                };
                let method = declaration.methods.get(member)?;
                (
                    method.symbol.clone(),
                    in_struct(&node.module, &declaration.name)
                        .with(ctx, &method.signature.param_list(ctx)),
                    defaults(&method.params),
                )
            }
            LoweringUnit::TraitMember { root, member, .. } => {
                let CheckedStmtOp::Trait(declaration) = &tables.statement(root)?.op else {
                    return None;
                };
                let method = declaration.methods.get(member)?;
                (
                    method.symbol.clone(),
                    // A default is its trait's method, enclosed by the
                    // trait's `_Self` binder, as a struct's method is by its
                    // struct's parameters.
                    outside
                        .with(ctx, &TraitDeclaration::self_list(ctx, &declaration.name))
                        .with(ctx, &method.signature.param_list(ctx)),
                    defaults(&method.params),
                )
            }
            LoweringUnit::Wrapper { wrapper, .. } => (
                wrapper.lowered_name.clone(),
                in_struct(&wrapper.module, &wrapper.declaration)
                    .with(ctx, &wrapper.signature.param_list(ctx)),
                Vec::new(),
            ),
            LoweringUnit::Constant { .. } => return Some((Self::initializer(ctx), Vec::new())),
            LoweringUnit::Destructor { .. }
            | LoweringUnit::FieldwiseConstructor { .. }
            | LoweringUnit::CopyConstructor { .. }
            | LoweringUnit::MoveConstructor { .. } => return None,
        };
        Some((Self::new(symbol, scope), defaults))
    }
}

/// What the lift knows of one body, a unit's or an open nested `def`'s.
#[derive(Debug)]
struct LiftFrame {
    /// Its path, which its nested declarations are named under.
    path: String,
    /// The statement of the nested `def` it is the body of, and the symbol its
    /// node is named from its open on.
    declares: Option<(CheckedStmtId, String)>,
    /// Whether it is a closure's, which has storage.
    storage: bool,
    /// The binders in scope at its root: a function's own, a method's or
    /// default wrapper's struct's and then its own, a trait default's trait's
    /// and then its own, those of the body around it and then its own for a
    /// nested `def`'s, none at module scope.
    scope: BinderScope,
    /// The index of each `comptime for` entered, outermost first.
    loops: Vec<Option<LoopIndex>>,
    /// The storage type of each closure in scope: the enclosing bodies', then
    /// those it declared.
    registry: HashMap<OwnerId, AstType>,
    /// The references to what this closure nests, in the order declared, that
    /// its storage's parameters are to lead. Each keeps its check-time name until
    /// the closure closes and its uses are known.
    withheld: Vec<WithheldReference>,
}

impl LiftFrame {
    fn new(path: String, scope: BinderScope) -> Self {
        Self {
            path,
            declares: None,
            storage: false,
            scope,
            loops: Vec::new(),
            registry: HashMap::new(),
            withheld: Vec::new(),
        }
    }

    fn loop_indices(&self) -> Vec<LoopIndex> {
        self.loops.iter().flatten().cloned().collect()
    }
}

/// A capture-free body nested in an open closure.
#[derive(Debug)]
struct WithheldReference {
    /// Its check-time symbol.
    name: String,
    /// The lifted one.
    symbol: String,
    /// The scope it is declared in.
    scope: BinderScope,
}

/// The names the check gave closures before their lift that a walk meets:
/// nested storage structs' and nested bodies' symbols.
#[derive(Default)]
struct CheckTimeNames(RefCell<HashSet<String>>);

impl ParameterReplacer for CheckTimeNames {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        (self.0.borrow_mut()).extend(nested_storage(walk.context(), AstType(ty)));
        Ok(None)
    }

    fn try_replace_symbol(
        &self,
        _walk: &mut Replacing<'_, Self>,
        symbol: &str,
        _arguments: &[PayloadTyArg],
    ) -> Replaced<(String, Vec<PayloadTyArg>)> {
        if mojito_symbol::symbol::is_nested_check_name(symbol) {
            self.0.borrow_mut().insert(symbol.to_string());
        }
        Ok(None)
    }
}

/// The binders in scope at a declaration: the enclosing struct's and
/// functions', then its own.
#[derive(Debug, Clone)]
struct BinderScope {
    /// The binders, in scope order.
    declarations: ParamList,
    /// The binders the lowered generator of a body nested here closes
    /// over, as the elaborator reads its scope (`binder_scope`): these, but
    /// restarted at a closure's storage parameters in its storage's method
    /// and at a lifted function's parameters in a compile-time expression
    /// lifted to one.
    applied: ParamList,
    /// The enclosing `comptime for` loops' variables, each checked binding
    /// with the index binder it denotes.
    loop_bindings: Vec<(OwnerId, ParamRef)>,
    /// Whether an open closure is around it, whose storage's parameters are to
    /// lead `applied`.
    open: bool,
}

impl BinderScope {
    /// The scope of no declaration.
    fn new(ctx: &Context) -> Self {
        Self {
            declarations: ParamList::new(ctx),
            applied: ParamList::new(ctx),
            loop_bindings: Vec::new(),
            open: false,
        }
    }

    /// The scope in the body of `declared`, which is declared here, its own
    /// parameters aside: a closure's storage's parameters stand for the binders.
    fn within(&self, ctx: &Context, declared: &DeclaredSite) -> Self {
        (declared.applied.as_ref())
            .map_or_else(|| self.clone(), |applied| self.applying(ctx, applied))
    }

    /// This scope, recorded in a closure while it was open, now that `closure`
    /// is the scope in its body.
    fn closed_in(&self, closure: &Self) -> Self {
        let mut applied = closure.applied.clone();
        applied.extend(self.applied.generator());
        Self {
            applied,
            open: closure.open,
            ..self.clone()
        }
    }

    /// These binders, then those of a declaration nested inside them.
    fn with(&self, ctx: &Context, declarations: &ParamList) -> Self {
        let mut scope = self.clone();
        scope.applied.extend(applied(ctx, declarations).generator());
        scope.declarations.extend(declarations.generator());
        scope
    }

    /// These binders, with a body nested here closing over `applied`
    /// alone.
    fn applying(&self, ctx: &Context, closed_over: &ParamList) -> Self {
        Self {
            applied: applied(ctx, closed_over),
            open: false,
            ..self.clone()
        }
    }

    /// The reference to the body `symbol` declared here, its generator
    /// applied to the binders it closes over, origins erased and each
    /// once, as the elaborator binds a nested body's enclosing binders.
    fn reference(&self, ctx: &Context, symbol: &str) -> NestedReference {
        let arguments = |list: &ParamList| -> Vec<ParamId> {
            let mut seen = HashSet::new();
            (list.params(ctx).arguments_params())
                .map(DeclaredParam::param_id)
                .filter(|id| seen.insert(id.clone()))
                .collect()
        };
        let enclosing = arguments(&self.declarations);
        let applied = arguments(&self.applied);
        let kept: Vec<usize> = (applied.iter())
            .filter_map(|id| enclosing.iter().position(|declared| declared == id))
            .collect();
        debug_assert_eq!(
            kept.len(),
            applied.len(),
            "`{symbol}` closes over a binder no scope around it declares"
        );
        NestedReference {
            symbol: symbol.to_string(),
            kept,
            enclosing: enclosing.len(),
        }
    }

    /// These binders, then the indices of the `comptime for` loops
    /// entered, outermost first.
    fn with_loops(&self, ctx: &Context, indices: &[LoopIndex]) -> Self {
        let mut scope = self.with(ctx, &LoopIndex::list(ctx, indices));
        scope.loop_bindings.extend(
            indices
                .iter()
                .filter_map(|index| Some((index.binding?, index.binder.clone()))),
        );
        scope
    }
}

/// The reference a [`ClosureLift`] makes of each the check made to one
/// capture-free nested body.
///
/// It selects among the arguments the check's reference has: a closure nested
/// around the reference may have moved one to its own storage's parameter.
#[derive(Debug, Clone)]
struct NestedReference {
    /// The lifted body.
    symbol: String,
    /// The position, among the leading arguments of the check's reference, of
    /// each binder the lifted body closes over.
    kept: Vec<usize>,
    /// How many leading arguments the check's reference has: every binder in
    /// scope where the body is declared, each once, its origins and their
    /// `mut=` binders aside.
    enclosing: usize,
}

/// The parameters `binders` declares, each as the argument that is itself.
fn own_arguments(ctx: &Context, binders: Option<AstType>) -> Vec<PayloadTyArg> {
    (binders.and_then(|list| list.dyn_cast::<GeneratorType>(ctx)))
        .map_or_default(|list| DeclaredParams::new(ctx, &list).own_arguments(ctx))
}

/// The names of the value parameters `types` name free, one by the reference
/// that names it alone.
pub fn value_names(ctx: &Context, types: &[AstType]) -> HashSet<String> {
    let names = ValueNames::default();
    let mut walk = Replacing::new(ctx, &names);
    for ty in types {
        // The collector never fails; the rebuilt type is discarded.
        let _ = walk.ty(ty.0);
    }
    names.0.into_inner()
}

/// What the lift of one part of a body ([`ClosureLift`]) collects, by the
/// statement node of each nested declaration.
struct Collector<'t> {
    ctx: &'t Context,
    tables: &'t CheckedTables,
    found: Vec<(CheckedStmtId, Lifted)>,
    /// The lifted reference to each capture-free nested body, by its
    /// check-time symbol ([`mojito_symbol::symbol::nested_check_name`]).
    references: HashMap<String, NestedReference>,
    /// Those found in an open closure ([`LiftFrame::withheld`]).
    withheld: Vec<WithheldReference>,
}

/// A nested declaration as its scope declares it ([`Collector::declare`]).
struct DeclaredSite {
    /// The symbol its body lowers to.
    body: String,
    path: String,
    /// The binders its storage declares; `None` for one without storage.
    applied: Option<ParamList>,
}

/// An expression of one lexical scope the check lifted to a function of
/// its own ([`CheckedTables::lifted_function`]), which declares the
/// lambdas in it: its node, the function, and the `comptime for`
/// statements of the scope enclosing it, outermost first.
struct LiftedSite {
    node: CheckedNodeId,
    function: String,
    loops: Vec<CheckedStmtId>,
}

/// A nested declaration as the check lifts it: its symbol, and its
/// storage's uses, `None` for one without storage or whose storage names a
/// binder its scope does not declare.
struct Lifted {
    symbol: String,
    uses: Option<CheckedClosureUses>,
}

impl Collector<'_> {
    /// Collect the uses of the closures of a nested declaration lowered as
    /// `symbol` and of path `path`, whose body is `body` and whose parameter
    /// defaults are `defaults` (by parameter name), declared where `scope` is in
    /// scope, with `registry` the storage type of each closure registered around
    /// it.
    fn declaration(
        &mut self,
        body: &[CheckedStmtId],
        defaults: &[(String, CheckedNodeId)],
        (symbol, path): (&str, &str),
        scope: &BinderScope,
        registry: &HashMap<OwnerId, AstType>,
    ) -> Result<(), String> {
        let mut sites = Vec::new();
        let mut lifted = Vec::new();
        self.tables
            .find_nested_defs(self.ctx, body, &mut Vec::new(), &mut sites, &mut lifted);
        self.scope(sites, path, scope, &mut registry.clone())?;
        self.lifted(lifted, scope)?;
        self.defaults(defaults, symbol, scope)
    }

    /// Collect the uses of the lambdas of `defaults`, each a scope of its own,
    /// the function its default is lifted to, which registers none of the
    /// closures of the body `symbol`.
    fn defaults(
        &mut self,
        defaults: &[(String, CheckedNodeId)],
        symbol: &str,
        scope: &BinderScope,
    ) -> Result<(), String> {
        for (parameter, default) in defaults {
            let defs = self.tables.lifted_lambda_defs(self.ctx, *default);
            self.scope(
                NestedDefSite::list(defs, &[]),
                &mojito_symbol::symbol::lifted_default_name(symbol, parameter),
                scope,
                &mut HashMap::new(),
            )?;
        }
        Ok(())
    }

    /// Collect the uses of the lambdas of each expression of `lifted`, one the
    /// check lifted from a body: a scope of their own, the function it is
    /// lifted to, which registers none of the body's closures and sees the
    /// binders in `scope`, where the expression is spelled.
    fn lifted(&mut self, lifted: Vec<LiftedSite>, scope: &BinderScope) -> Result<(), String> {
        let ctx = self.ctx;
        for site in lifted {
            let defs = self.tables.lifted_lambda_defs(ctx, site.node);
            let applied = self.lifted_parameters(site.node, scope);
            self.scope(
                NestedDefSite::list(defs, &site.loops),
                &site.function,
                &scope.applying(ctx, &applied),
                &mut HashMap::new(),
            )?;
        }
        Ok(())
    }

    /// The parameters of the function the expression of node `node` is lifted
    /// to, among the binders `scope` declares: those its application names, in
    /// argument order.
    fn lifted_parameters(&self, node: CheckedNodeId, scope: &BinderScope) -> ParamList {
        let ctx = self.ctx;
        let declared = scope.declarations.params(ctx);
        let mut lifted = ParamList::new(ctx);
        let named = self
            .tables
            .expression(node)
            .and_then(lifted_application)
            .and_then(|application| application.application(ctx))
            .into_iter()
            .flat_map(|(_, args)| args)
            .filter_map(|arg| (declared.params().iter()).find(|param| param.is_applied(ctx, *arg)));
        for param in named {
            lifted.declare(Parameter::of(param));
        }
        lifted
    }

    /// Collect the uses of the declarations `sites` of one lexical scope of
    /// the body of path `parent`, where `scope` is in scope and `registry`
    /// holds the closures declared before them, its own and the enclosing
    /// scopes', then those nested in each: every one of `sites` is registered
    /// before any body is entered, and a closure's storage refers only to those
    /// registered before it. Each is named under `parent`.
    fn scope(
        &mut self,
        sites: Vec<NestedDefSite>,
        parent: &str,
        scope: &BinderScope,
        registry: &mut HashMap<OwnerId, AstType>,
    ) -> Result<(), String> {
        let tables = self.tables;
        let sites: Vec<(&CheckedDef, Vec<LoopIndex>, CheckedStmtId)> = sites
            .into_iter()
            .filter_map(|site| {
                let def = tables.def(site.node)?;
                Some((def, site.loop_indices(self.ctx, tables), site.node))
            })
            .collect();
        let mut bodies = Vec::with_capacity(sites.len());
        for site in &sites {
            bodies.push(self.declare(site, parent, scope, registry)?);
        }
        for ((def, loops, _), declared) in sites.into_iter().zip(bodies) {
            let enclosing = scope.with_loops(self.ctx, &loops);
            let enclosing = enclosing.within(self.ctx, &declared);
            self.declaration(
                &def.body,
                &defaults(&def.params),
                (&declared.body, &declared.path),
                &enclosing.with(self.ctx, &def.signature.param_list(self.ctx)),
                registry,
            )?;
        }
        Ok(())
    }

    /// Make each reference to `name`, the check-time symbol of a body declared
    /// in `scope`, one to the lifted `symbol`, or withhold it until the open
    /// closure around it closes.
    fn refer(&mut self, name: &str, symbol: &str, scope: BinderScope) {
        if scope.open {
            self.withheld.push(WithheldReference {
                name: name.to_string(),
                symbol: symbol.to_string(),
                scope,
            });
        } else {
            (self.references).insert(name.to_string(), scope.reference(self.ctx, symbol));
        }
    }

    /// Collect the uses of the declaration at `node`, whose `def` is `def`, in
    /// the body of path `parent`, and register its storage.
    fn declare(
        &mut self,
        (def, loops, node): &(&CheckedDef, Vec<LoopIndex>, CheckedStmtId),
        parent: &str,
        scope: &BinderScope,
        registry: &mut HashMap<OwnerId, AstType>,
    ) -> Result<DeclaredSite, String> {
        let tables = self.tables;
        let name = def.name.as_str();
        let path = mojito_symbol::symbol::nested_lifted_name(parent, &def.symbol);
        let symbol = if def.storage.is_some() {
            mojito_symbol::symbol::nested_lifted_name(parent, name)
        } else {
            path.clone()
        };
        let in_scope = scope.with(self.ctx, &LoopIndex::list(self.ctx, loops));
        if let Some(statement) = tables.statement(*node) {
            let name = mojito_symbol::symbol::nested_check_name(statement.syntax_id);
            self.refer(&name, &symbol, in_scope.clone());
        }
        let uses = (def.storage.as_ref()).map_or(Ok(None), |storage| {
            closure_uses(
                (self.ctx, tables),
                def,
                storage,
                &mojito_symbol::symbol::closure_storage_name(&symbol),
                &in_scope,
                registry,
            )
        })?;
        let binding = tables
            .statement(*node)
            .and_then(|statement| statement.binding);
        if let Some(binding) = binding {
            let ctx = self.ctx;
            let registered = match &uses {
                Some(uses) => Some((
                    mojito_symbol::symbol::closure_storage_name(&symbol),
                    own_arguments(ctx, uses.binders),
                )),
                None if def.storage.is_none() => {
                    let closed_over = applied(ctx, &in_scope.declarations);
                    let own = closed_over.params(ctx).own_arguments(ctx);
                    Some((symbol.clone(), own))
                }
                None => None,
            };
            if let Some((name, own)) = registered {
                registry.insert(binding, AstType(application(ctx, &name, own)));
            }
        }
        // A body with storage is its storage's method, whose defaults are
        // lifted under the method's symbol.
        let body = if uses.is_some() {
            mojito_symbol::symbol::closure_method_name(&symbol, name)
        } else {
            symbol.clone()
        };
        // Its storage's parameters stand for the binders it names,
        // which lead the scope of the method and of what is nested in it.
        let applied = (uses.as_ref()).map(|uses| {
            (uses.binders.and_then(|list| list.dyn_cast(self.ctx)))
                .map_or_else(|| ParamList::new(self.ctx), |list| ParamList::of(&list))
        });
        self.found.push((*node, Lifted { symbol, uses }));
        Ok(DeclaredSite {
            body,
            path,
            applied,
        })
    }
}

/// The parameter defaults of `params`, by parameter name.
fn defaults(params: &[crate::checked::CheckedFnParam]) -> Vec<(String, CheckedNodeId)> {
    params
        .iter()
        .filter_map(|param| Some((param.name.clone(), param.default?)))
        .collect()
}

/// The expressions of statement `op` whose lambdas declare nested
/// functions in its scope: the statement's own value expressions, which
/// for a module `comptime` is its value alone. A declaration's parameter
/// defaults and constraints declare none.
fn statement_lambda_operands(op: &CheckedStmtOp) -> Vec<CheckedNodeId> {
    match op {
        CheckedStmtOp::Def(_) | CheckedStmtOp::Struct(_) | CheckedStmtOp::Trait(_) => Vec::new(),
        CheckedStmtOp::Comptime { value, .. } => vec![*value],
        _ => op.expressions(),
    }
}

/// The uses of the closure `def`, whose storage the check declared as
/// `storage` and names `name`, declared where `in_scope` is in scope, with
/// `registry` the storage type of each closure registered before it: the
/// binders its fields, its signature, and its body name ([`binder_uses`]),
/// in scope order, declared as the struct's own parameters too; its body
/// is the storage's method, as upstream's `liftClosureIntoMethod` makes
/// every closure body. A reference field to a
/// registered closure names the binders that closure's storage is applied
/// to. `None` for one whose fields name a binder the scope does not
/// declare.
///
/// # Errors
///
/// A binder whose type cannot be rebuilt over the struct's own.
fn closure_uses(
    (ctx, tables): (&Context, &CheckedTables),
    def: &CheckedDef,
    storage: &CheckedClosureStorage,
    name: &str,
    in_scope: &BinderScope,
    registry: &HashMap<OwnerId, AstType>,
) -> Result<Option<CheckedClosureUses>, String> {
    // A reference field names the binders its referent names.
    let contents: Vec<AstType> = storage
        .fields
        .iter()
        .zip(&def.captures)
        .map(|(field, capture)| match field.reference {
            Some(_) => registry.get(&capture.binding).copied().unwrap_or(field.ty),
            None => field.ty,
        })
        .collect();
    let names_binder = |ty: AstType, id: &ParamId| {
        ty.mentions(ctx, &|ty| {
            type_binder(ctx, ty).is_some_and(|binder| binder == *id)
        })
    };
    let values = value_names(ctx, &contents);
    let mut uses = binder_uses(ctx, tables, def, in_scope, registry);
    uses.name_origins(ctx, &contents);
    let named = |param: &DeclaredParam<'_>| {
        if param.is_origin() {
            return uses.origins.contains(&param.param_id());
        }
        let (id, name) = (param.param_id(), param.keyword());
        values.contains(name)
            || contents.iter().any(|ty| names_binder(*ty, &id))
            || uses.ids.contains(&id)
            || uses.names.contains(name)
    };
    let declared = in_scope.declarations.params(ctx);
    let used = (declared.params().iter())
        .filter(|param| named(param))
        .map(DeclaredParam::param_id)
        .collect();
    let used = declared.with_named(ctx, used);
    let used = |param: &DeclaredParam<'_>| used.contains(&param.param_id());
    // A pack's implicit list binder (`Ts.values`) is a parameter wherever
    // its pack is: the pack's declared type and every element read name it.
    let binders = (in_scope.declarations).filtered(ctx, |param| {
        used(param) || declared.list_pack(ctx, param).is_some_and(&used)
    });
    let kept = binders.params(ctx);
    let unbound = contents.iter().any(|ty| {
        ty.mentions(ctx, &|ty| {
            type_binder(ctx, ty).is_some_and(|binder| {
                !(kept.params().iter()).any(|param| param.is_among(std::slice::from_ref(&binder)))
            })
        })
    }) || values
        .iter()
        .any(|name| !(kept.params().iter()).any(|param| param.keyword() == name));
    if unbound {
        return Ok(None);
    }
    let mut parameters = (binders.owned_at(ctx, name)).map_err(|error| error.to_string())?;
    let origins = storage.origin_parameters(ctx, name, binders.len());
    parameters.extend(origins.generator());
    let recorded = |list: ParamList| (!list.is_empty()).then(|| AstType(list.finish(ctx)));
    Ok(Some(CheckedClosureUses {
        binders: recorded(binders),
        parameters: recorded(parameters),
    }))
}

/// The binders a closure names ([`binder_uses`]): by identity, and by the
/// spelling of a value binder.
struct BinderUses {
    ids: HashSet<ParamId>,
    names: HashSet<String>,
    /// Each parameter named where an origin may be, an origin's among them.
    origins: HashSet<ParamId>,
}

impl BinderUses {
    /// Add the origin parameters `types` name.
    fn name_origins(&mut self, ctx: &Context, types: &[AstType]) {
        (self.origins).extend((types.iter()).flat_map(|ty| named_in(ctx, &PayloadTyArg::Ty(ty.0))));
    }
}

/// The parameters of `declared` a body nested in their declaration is applied
/// to ([`BinderScope::reference`]).
fn applied(ctx: &Context, declared: &ParamList) -> ParamList {
    declared.filtered(ctx, DeclaredParam::is_argument)
}

/// The enclosing binders a closure's declaration `def` names, among those
/// `in_scope` declares: by identity, a type binder a type of its
/// signature or its body mentions, or the `comptime for` index a body
/// read binds; by name, a value binder such a type, a parameter
/// expression, or a body read spells. The body includes the declarations
/// nested in it, as upstream's `usesFromAbove` covers nested ops. A read of a
/// body in `registry` names the binders that body is applied to. The
/// closure's own parameters shadow the enclosing binders they spell.
fn binder_uses(
    ctx: &Context,
    tables: &CheckedTables,
    def: &CheckedDef,
    in_scope: &BinderScope,
    registry: &HashMap<OwnerId, AstType>,
) -> BinderUses {
    fn attribute(argument: &CheckedParamArg) -> Option<&PayloadTyArg> {
        match argument {
            CheckedParamArg::Attribute { value, .. } => value.as_ref(),
            CheckedParamArg::Named { value, .. } => attribute(value),
            CheckedParamArg::Value(_) => None,
        }
    }
    fn signature_types(signature: &crate::checked::CheckedSignature) -> Vec<AstType> {
        signature
            .params
            .iter()
            .flatten()
            .chain(&signature.result)
            .chain(
                signature
                    .effect
                    .as_ref()
                    .and_then(|effect| effect.error.as_ref()),
            )
            .copied()
            .collect()
    }
    let mut types = signature_types(&def.signature);
    let mut origins = HashSet::new();
    let mut exprs: Vec<ParamKey> = Vec::new();
    let mut names = HashSet::new();
    let mut ids = HashSet::new();
    let mut reads = Vec::new();
    let mut declared: HashSet<OwnerId> =
        def.captures.iter().map(|capture| capture.binding).collect();
    let mut visit = |walked: Walked<'_>| {
        match walked {
            Walked::Statement(statement) => {
                declared.extend(statement.binding);
                types.extend(statement.binding_ty);
                if let CheckedStmtOp::Def(nested) = &statement.op {
                    types.extend(signature_types(&nested.signature));
                }
            }
            Walked::Expression(expression) => {
                types.extend([&expression.ty, &expression.place_ty].into_iter().flatten());
                declared.extend(
                    expression
                        .comprehension_bindings
                        .iter()
                        .map(|binding| binding.owner),
                );
                match &expression.op {
                    CheckedOp::Identifier(name, _) | CheckedOp::Call { name, .. } => {
                        reads.push((name.clone(), expression.binding));
                    }
                    CheckedOp::TypeValue { ty: Some(ty), .. } => types.push(*ty),
                    _ => {}
                }
                let param_args: Vec<&CheckedParamArg> = match &expression.op {
                    CheckedOp::Call { param_args, .. } | CheckedOp::Invoke { param_args, .. } => {
                        crate::checked::bracket_arguments(param_args).collect()
                    }
                    CheckedOp::Index { index, .. } => vec![index],
                    _ => Vec::new(),
                };
                for argument in param_args.into_iter().filter_map(attribute) {
                    match argument {
                        PayloadTyArg::Ty(ty) => types.push(AstType(*ty)),
                        PayloadTyArg::Val(key) => match as_type(ctx, *key) {
                            Some(ty) => types.push(AstType(ty)),
                            None if key.is_constant(ctx) => {}
                            None => exprs.push(*key),
                        },
                        PayloadTyArg::Origin(_) => origins.extend(named_in(ctx, argument)),
                    }
                }
                if let CheckedOp::ParamConstant {
                    value,
                    lifted: None,
                    ..
                } = &expression.op
                {
                    exprs.push(value.key());
                }
                if let CheckedOp::Mlir { op, .. } = &expression.op {
                    exprs.extend(op.attributes().into_iter().map(|value| value.key()));
                }
                if let CheckedOp::Variant { op, .. } = &expression.op {
                    let (spelled, indices) = op.attributes();
                    types.extend(spelled.into_iter().copied());
                    exprs.extend(indices);
                }
            }
        }
        WalkResult::Advance
    };
    tables.walk(&def.body, &mut visit);
    for default in def.params.iter().filter_map(|param| param.default) {
        tables.walk_expression(default, &mut visit);
    }
    // A read of a name the body does not declare is a read of an
    // enclosing binder of that name, or of the `comptime for` index its
    // binding is.
    for (name, binding) in reads {
        if binding.is_some_and(|binding| declared.contains(&binding)) {
            continue;
        }
        types.extend(binding.and_then(|binding| registry.get(&binding)));
        ids.extend(
            in_scope
                .loop_bindings
                .iter()
                .filter(|(loop_binding, _)| Some(*loop_binding) == binding)
                .map(|(_, binder)| binder.id.clone()),
        );
        names.insert(name);
    }
    for &expr in &exprs {
        param::visit(ctx, expr, &mut |key| {
            if let Some(binder) = key.decl_ref(ctx).filter(|_| !key.is_origin(ctx)) {
                names.insert(binder.name.clone());
                ids.extend(binder.reference().ok().map(|reference| reference.id));
            }
        });
    }
    origins.extend((exprs.iter()).flat_map(|expr| named_in(ctx, &PayloadTyArg::Val(*expr))));
    names.extend(value_names(ctx, &types));
    let mut uses = BinderUses {
        ids: HashSet::new(),
        names: HashSet::new(),
        origins,
    };
    uses.name_origins(ctx, &types);
    // `mentions` does not descend into a reference: each referent is
    // walked in turn.
    let mut pending = types;
    let mentioned = RefCell::new(ids);
    while let Some(ty) = pending.pop() {
        let referents = RefCell::new(Vec::new());
        // The walk collects, so its answer says nothing.
        let _ = ty.mentions(ctx, &|ty| {
            mentioned.borrow_mut().extend(type_binder(ctx, ty));
            referents.borrow_mut().extend(ty.referent(ctx));
            false
        });
        pending.extend(referents.into_inner());
    }
    let ids = mentioned.into_inner();
    let list = (def.signature.parameters).and_then(|list| list.dyn_cast::<GeneratorType>(ctx));
    let declared = (list.as_deref()).map(|list| DeclaredParams::new(ctx, list));
    let declared = declared.iter().flat_map(DeclaredParams::arguments_params);
    for own in (declared.map(|param| param.pog.name.as_str()))
        .chain(def.params.iter().map(|param| param.name.as_str()))
    {
        names.remove(own.trim_start_matches('*'));
    }
    BinderUses { ids, names, ..uses }
}

/// The identity of the type parameter `ty` is.
fn type_binder(ctx: &Context, ty: AstType) -> Option<ParamId> {
    Some(ty.type_binder(ctx)?.reference().ok()?.id)
}

/// The storage struct nested in a closure's declaration that a closure's
/// own value type names before the lift
/// ([`mojito_symbol::symbol::nested_closure_storage_name`]), `None` for any
/// other type. Its arguments are the captured origins its origin
/// parameters are applied to.
fn nested_storage(ctx: &Context, ty: AstType) -> Option<String> {
    let applied = ty.dyn_cast::<StructType>(ctx)?;
    let origins = |argument: &PayloadTyArg| matches!(argument, PayloadTyArg::Origin(_));
    (mojito_symbol::symbol::is_closure_storage_name(&applied.symbol)
        && applied.args.iter().all(origins))
    .then(|| applied.symbol.clone())
}

/// A lifted storage struct, applied to the binders its closure names.
#[derive(Debug)]
struct LiftedStorage {
    name: String,
    arguments: Vec<PayloadTyArg>,
}

/// The value parameters a walk meets, by name.
#[derive(Default)]
struct ValueNames(RefCell<HashSet<String>>);

impl ParameterReplacer for ValueNames {
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        let ctx = walk.context();
        let Some(binder) = key.decl_ref(ctx).filter(|_| !key.is_origin(ctx)) else {
            return Ok(None);
        };
        let named = walk.outside(binder).map(|binder| binder.name);
        self.0.borrow_mut().extend(named);
        Ok(Some(key))
    }

    fn binds(&self, _binder: &ScopedBinder) -> bool {
        true
    }
}

/// The rewrite a [`ClosureLift`] applies at every type its body records: a closure's nested storage struct
/// becomes the lifted one, applied to its uses and then to the origins the
/// occurrence applies the nested one to.
struct ClosureStorageTypes<'a>(&'a HashMap<String, LiftedStorage>);

impl ParameterReplacer for ClosureStorageTypes<'_> {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        let lifted = nested_storage(ctx, AstType(ty)).and_then(|nested| self.0.get(&nested));
        Ok(lifted
            .zip(dyn_cast::<StructType>(ctx, ty))
            .map(|(lifted, nested)| {
                let arguments = lifted.arguments.iter().chain(&nested.args).cloned();
                application(ctx, &lifted.name, arguments.collect())
            }))
    }
}

/// The rewrite a [`ClosureLift`] applies at every value its body records: a reference to a nested body by its
/// check-time symbol becomes the lifted reference, applied next to the
/// arguments a bracket bound to the body's own binders (`inner[5]`), which
/// follow the enclosing ones.
struct NestedReferences<'a>(&'a HashMap<String, NestedReference>);

impl ParameterReplacer for NestedReferences<'_> {
    fn try_replace_symbol(
        &self,
        _walk: &mut Replacing<'_, Self>,
        symbol: &str,
        arguments: &[PayloadTyArg],
    ) -> Replaced<(String, Vec<PayloadTyArg>)> {
        Ok(self.0.get(symbol).map(|reference| {
            let kept = reference.kept.iter().filter_map(|at| arguments.get(*at));
            let own = arguments.iter().skip(reference.enclosing);
            let arguments = kept.chain(own).cloned().collect();
            (reference.symbol.clone(), arguments)
        }))
    }
}

/// The application `expression` is when it is the parameter constant of a
/// lifted expression ([`CheckedOp::ParamConstant`]'s `lifted`).
const fn lifted_application(expression: &crate::checked::CheckedExpr) -> Option<ParamKey> {
    match &expression.op {
        CheckedOp::ParamConstant {
            value,
            lifted: Some(_),
            ..
        } => Some(value.key()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checked::{
        CheckedExpr, DeclarationSites, EffectFacts, StoragePassability, ValueCategory,
    };
    use mojito_common::token::SyntaxId;
    use std::sync::Arc;

    #[test]
    fn a_body_naming_anothers_lifted_closure_is_found() {
        let ctx = &Context::new();
        let name = mojito_symbol::symbol::nested_closure_storage_name(SyntaxId(7));
        let uses = CheckedClosureUses {
            binders: None,
            parameters: None,
        };
        assert_eq!(
            closure_and_reader(ctx, &name, Some(uses)).unlifted_names(ctx, &HashMap::new()),
            std::slice::from_ref(&name)
        );
        assert!(
            (closure_and_reader(ctx, &name, None).unlifted_names(ctx, &HashMap::new())).is_empty(),
            "a closure that was not lifted keeps its name"
        );
    }

    /// A reference to a body nested in an open closure keeps its check-time name.
    /// The close selects, among the arguments the check gave it, those at the
    /// binders the closure's storage declares, whatever a closure nested in it has
    /// made of them.
    #[test]
    fn an_open_closure_withholds_the_references_to_what_it_nests() {
        let ctx = &Context::new();
        let list = |owner: &str, slots: &[(usize, &str)]| {
            let mut list = ParamList::new(ctx);
            for (slot, name) in slots {
                let binder = ParamRef {
                    id: ParamId::new(owner, *slot),
                    name: (*name).into(),
                };
                list.declare(Parameter::of_value(&binder, AstType::int(ctx).0));
            }
            list
        };
        let declared = list("run", &[(0, "unused"), (1, "n")]);
        let function = BinderScope::new(ctx).with(ctx, &declared);
        let own = list("outer", &[(0, "m")]);
        let mut open = function.applying(ctx, &ParamList::new(ctx));
        open.open = true;
        let mut collector = Collector {
            ctx,
            tables: &CheckedTables::default(),
            found: Vec::new(),
            references: HashMap::new(),
            withheld: Vec::new(),
        };
        collector.refer("$nested$7", "helper", open.with(ctx, &own));
        assert!(collector.references.is_empty());
        let withheld = collector.withheld.pop().expect("it is withheld");

        let named = list("run", &[(1, "n")]);
        let closed = (withheld.scope).closed_in(&function.applying(ctx, &named));
        collector.refer(&withheld.name, &withheld.symbol, closed);
        assert!(collector.withheld.is_empty());
        let reference = &collector.references["$nested$7"];
        assert_eq!((&reference.kept, reference.enclosing), (&vec![1, 2], 3));

        let values: Vec<PayloadTyArg> = ["Unused", "Moved", "M", "Own"]
            .map(|name| PayloadTyArg::Ty(application(ctx, name, Vec::new())))
            .to_vec();
        let names = NestedReferences(&collector.references);
        let renamed = Replacing::new(ctx, &names).symbol("$nested$7", &values);
        let expected = ("helper".to_string(), values[1..].to_vec());
        assert_eq!(renamed.expect("it closes"), expected);

        let signature = AstType::int(ctx).0;
        let callee = |symbol: &str, arguments: &[PayloadTyArg]| FuncSymbolAttr {
            symbol: symbol.to_string(),
            arguments: arguments.to_vec(),
            signature,
        };
        let references = LiftedReferences(collector.references);
        let named = |callee: &FuncSymbolAttr| references.callee(ctx, callee).expect("it closes");
        let helper = callee("helper", &values[1..]);
        assert_eq!(named(&callee("$nested$7", &values)), Some(helper.clone()));
        assert_eq!(named(&helper), Some(helper), "it is named once");
    }

    /// A nested `def`'s own node has the name it lowers to from its open on, a
    /// closure's its storage's method.
    #[test]
    fn an_open_def_is_named_in_its_node() {
        let ctx = &Context::new();
        for (capture_list, lowered) in [(true, "run$inner$__storage.inner"), (false, "run$inner")] {
            let program = closure_and_reader(ctx, "Reader", None);
            let mut node = program.tables().statements[0].clone();
            let CheckedStmtOp::Def(def) = &mut node.op else {
                panic!("it is a def");
            };
            def.symbol = "inner".to_string();
            def.capture_list = capture_list;
            def.storage = None;
            let mut body = BodyLift::new("run".to_string(), BinderScope::new(ctx));
            body.enter(ctx, node.id, def);
            let (mut types, mut parameters, mut effects) = Default::default();
            let sites = SiteTypes {
                checked_types: &mut types,
                generic_parameters: &mut parameters,
                declaration_effects: &mut effects,
            };
            let tables = &mut CheckedTables::default();
            ClosureLift::new(ctx, tables, sites).rewrite_statement(&body, &mut node);
            let CheckedStmtOp::Def(def) = &node.op else {
                panic!("it is a def");
            };
            assert_eq!(def.lowered(), lowered);
        }
    }

    /// A program of a nested `def` whose storage recorded `uses`, and of an
    /// expression typed by the storage struct `name`.
    fn closure_and_reader(
        ctx: &Context,
        name: &str,
        uses: Option<CheckedClosureUses>,
    ) -> CheckedProgram {
        let storage = CheckedClosureStorage {
            name: mojito_symbol::symbol::closure_storage_name("outer$inner"),
            fields: Vec::new(),
            origin_arguments: Vec::new(),
            contract: AstType::int(ctx),
            collector: None,
            writes: false,
            copyable: true,
            passability: StoragePassability::MemoryOnly,
            uses,
            parameters_by_address: Vec::new(),
        };
        let def = CheckedDef {
            name: "inner".to_string(),
            symbol: "outer$inner".to_string(),
            signature: crate::checked::CheckedSignature::default(),
            params: Vec::new(),
            positional_only: None,
            keyword_only: None,
            raises: false,
            where_clauses: Vec::new(),
            body: Vec::new(),
            captures: Vec::new(),
            capture_list: true,
            storage: Some(storage),
            inline: mojito_dialect::declaration::InlineLevel::Automatic,
            unavailable: false,
        };
        let mut tables = CheckedTables::default();
        tables.statements.push(CheckedStmt {
            id: CheckedStmtId(0),
            op: CheckedStmtOp::Def(Box::new(def)),
            span: (0, 1),
            module: None,
            syntax_id: SyntaxId(7),
            binding: None,
            binding_ty: None,
        });
        tables.expressions.push(CheckedExpr {
            id: CheckedNodeId(0),
            op: CheckedOp::Bool(true),
            span: (2, 3),
            source: None,
            syntax_id: SyntaxId(8),
            ty: Some(AstType(application(ctx, name, Vec::new()))),
            place_ty: None,
            category: ValueCategory::Value,
            binding: None,
            effects: EffectFacts::default(),
            comprehension_bindings: Vec::new(),
        });
        CheckedProgram::installed(
            tables,
            DeclarationSites::default(),
            Arc::default(),
            Arc::default(),
            None,
        )
    }
}
