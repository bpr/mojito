//! The enclosing binders each closure names, collected once its body is
//! checked.
//!
//! Upstream's `usesFromAbove` collects the values a closure uses from above
//! after its body is emitted: `emitClosureInstance` applies the closure's
//! storage struct to them, and `liftClosure` declares them as the struct's
//! own parameters.
//!
//! [`ClosureLift`] lifts the closures of one body at a time, over the checked
//! tables and declaration sites before a [`CheckedProgram`] holds them, and
//! records what it collects on each storage
//! ([`CheckedClosureStorage::uses`]). It names each nested
//! declaration and storage struct as it goes ([`CheckedDef::symbol`],
//! [`CheckedClosureStorage::name`]), under the symbol of the body declaring
//! it, as upstream's front end names a lifted closure where it lifts it.
//! Last, as `liftClosure` replaces every use of a nested op's symbol, it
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
    CheckedTables, ComptimeIteration, FunctionReference, GenericSite, Rewrite, RewriteTypes,
    SiteTypes, WalkResult, Walked,
};
use crate::unit::LoweringUnit;
use mojito_ast::call::CompileTimeParam;

use mojito_common::owner::OwnerId;
use mojito_dialect::declaration::TraitDeclaration;
use mojito_dialect::kgen::declared_params::{DeclaredParam, DeclaredParams, named_in};
use mojito_dialect::kgen::param::binder::{ParamId, ParamRef};
use mojito_dialect::kgen::param::type_value::as_type;
use mojito_dialect::kgen::param::{self, ParamKey};
use mojito_dialect::kgen::param_list::{ParamList, Parameter};
use mojito_dialect::kgen::parameter_replacer::{
    ParameterReplacer, Replaced, Replacing, ScopedBinder,
};
use mojito_dialect::kgen::types::GeneratorType;
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::types::StructType;
use mojito_dialect::types::{PayloadTyArg, dyn_cast};
use mojito_symbol::symbol_ref::SymbolRef;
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
    /// The index of each `comptime for` loop around the declaration, outermost
    /// first: the binders of the regions it is declared in.
    pub fn loop_indices(&self, ctx: &Context, tables: &CheckedTables) -> Vec<LoopIndex> {
        (self.loops.iter())
            .filter_map(|id| tables.comptime_loop_index(ctx, *id))
            .collect()
    }
}

/// A `comptime for` index in scope: the binder the check recorded on the
/// loop's iterable, of its iterator's type, and the loop variable's checked
/// binding.
#[derive(Clone)]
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

    /// The index the `comptime for` statement `id` binds, as its body sees
    /// it; `None` for any other statement, or one the check recorded no
    /// iteration on.
    fn comptime_loop_index(&self, ctx: &Context, id: CheckedStmtId) -> Option<LoopIndex> {
        let node = self.statement(id)?;
        let CheckedStmtOp::ComptimeFor {
            iteration: Some(iteration),
            ..
        } = &node.op
        else {
            return None;
        };
        Some(LoopIndex::of(ctx, iteration, node.binding))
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
            out.extend(
                (self.statement_lambda_defs(ctx, node).into_iter()).map(|node| NestedDefSite {
                    node,
                    loops: loops.clone(),
                }),
            );
            for expression in statement_lambda_operands(&node.op) {
                self.walk_expression(expression, &mut |walked| match walked {
                    Walked::Expression(expression) => {
                        match self.lifted_function(ctx, expression.id) {
                            Some(function) => {
                                lifted.push(LiftedSite {
                                    node: expression.id,
                                    function: function.to_string(),
                                    loops: loops.clone(),
                                });
                                WalkResult::Skip
                            }
                            None => WalkResult::SkipBodies,
                        }
                    }
                    Walked::Statement(_) => WalkResult::SkipBodies,
                });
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

    /// The `def` of the declaration at statement node `id`.
    fn def(&self, id: CheckedStmtId) -> Option<&CheckedDef> {
        match &self.statement(id)?.op {
            CheckedStmtOp::Def(def) => Some(def),
            _ => None,
        }
    }
}

/// The lift of the closures of a checked module, one body at a time, as
/// upstream's `emitClosureInstance` and `ClosureEmitter::emitClosure` lift a
/// closure where its own declaration resolves.
///
/// It reads and rewrites the sealed `tables` and the `sites` they were sealed
/// with, whose types are nodes of `ctx`.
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

    /// Lift the closures of `unit`'s body, which is sealed.
    ///
    /// # Errors
    ///
    /// A closure whose uses cannot be collected, which names it.
    pub fn unit(&mut self, unit: LoweringUnit<'_>) -> Result<(), String> {
        Body::of(self.ctx, self.tables, &self.sites, unit).map_or(Ok(()), |body| self.body(&body))
    }

    /// Lift the closures of the module initializer's `statements`.
    pub fn initializer(&mut self, statements: Vec<CheckedStmtId>) -> Result<(), String> {
        self.body(&Body {
            statements,
            defaults: Vec::new(),
            symbol: mojito_symbol::symbol::MODULE_INITIALIZER.to_string(),
            scope: BinderScope::new(self.ctx),
        })
    }

    /// Lift the closures `body` declares.
    ///
    /// Each nested declaration is named under the symbol of the body
    /// declaring it ([`CheckedDef::symbol`]): `body`'s own, a parameter
    /// default's lifted function for a lambda in it, the function a
    /// compile-time expression is lifted to for a lambda in that
    /// ([`CheckedTables::lifted_function`]), and a storage's method for a
    /// body that is one. Each closure storage records the enclosing binders
    /// its closure names ([`CheckedClosureStorage::uses`]). A closure's scope
    /// is `body`'s, with the indices of the `comptime for` loops around it
    /// and the parameters of each declaration it is nested in.
    ///
    /// Then each reference to a capture-free nested body by its check-time
    /// symbol becomes the lifted one, each closure's type becomes its storage
    /// struct applied to its uses, and each call through a closure selects
    /// that struct's `__call__`. A declaration no lowering reaches keeps its
    /// check-time symbol, and a closure whose storage names no uses keeps its
    /// type.
    fn body(&mut self, body: &Body) -> Result<(), String> {
        let ctx = self.ctx;
        let mut collector = Collector {
            ctx,
            tables: self.tables,
            found: Vec::new(),
            references: HashMap::new(),
        };
        collector.declaration(
            &body.statements,
            &body.defaults,
            &body.symbol,
            &body.scope,
            &HashMap::new(),
        )?;
        let (found, references) = (collector.found, collector.references);
        if found.is_empty() {
            return Ok(());
        }
        let nodes = body.nodes(self.tables);
        let closures: Vec<CheckedStmtId> = found.iter().map(|(id, _)| *id).collect();
        for (id, lifted) in found {
            self.tables.set_lifted(id, lifted);
        }
        self.rewrite(
            &nodes,
            &mut Replacing::new(ctx, &NestedReferences(references)),
        );
        let storages = self.storage_types(&closures);
        if storages.is_empty() {
            return Ok(());
        }
        for (id, target) in self.storage_calls(&nodes, &storages) {
            let node = &mut self.tables.expressions[id.0 as usize];
            if let Some(selected) = node.op.callee_slot() {
                selected.get_or_insert_default().retarget(&target);
            }
        }
        self.rewrite(
            &nodes,
            &mut Replacing::new(ctx, &ClosureStorageTypes(&storages)),
        );
        Ok(())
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

    /// Each call among `nodes` through a closure one of `storages` types,
    /// with the `__call__` of its storage: a call naming a binding the closure
    /// types, invoking an expression it types, or naming the `__call__`
    /// method of an expression it types, at explicit compile-time parameters
    /// or not. A binding's type is its statement's, and a `def`'s is its
    /// function type.
    fn storage_calls(
        &self,
        nodes: &BodyNodes,
        storages: &HashMap<String, LiftedStorage>,
    ) -> Vec<(CheckedNodeId, String)> {
        let (ctx, tables) = (self.ctx, &*self.tables);
        let bindings: HashMap<OwnerId, AstType> = (nodes.statements.iter())
            .filter_map(|id| {
                let statement = tables.statement(*id)?;
                let ty = statement.binding_ty.or_else(|| match statement.op {
                    CheckedStmtOp::Def(_) => self.function_type(statement),
                    _ => None,
                })?;
                Some((statement.binding?, ty))
            })
            .collect();
        (nodes.expressions.iter())
            .filter_map(|id| {
                let node = tables.expression(*id)?;
                let callee = match &node.op {
                    CheckedOp::Call { .. } => *bindings.get(&node.binding?)?,
                    CheckedOp::MethodCall { object, method, .. } if method == "__call__" => {
                        tables.expression(*object)?.ty?
                    }
                    CheckedOp::Invoke { callee, .. } => {
                        let called = tables.method_receiver(&node.op).unwrap_or(*callee);
                        tables.expression(called)?.ty?
                    }
                    _ => return None,
                };
                let name = &storages.get(&nested_storage(ctx, callee)?)?.name;
                Some((
                    node.id,
                    mojito_symbol::symbol::qualified_method_symbol(name, "__call__", None),
                ))
            })
            .collect()
    }

    /// Rebuild through `rewrite` every type `nodes` hold, and every type the
    /// sites of each `def` among them hold.
    fn rewrite(&mut self, nodes: &BodyNodes, rewrite: &mut dyn Rewrite) {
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

impl CheckedProgram {
    /// The names the check gave lifted closures before their lift
    /// ([`mojito_symbol::symbol::nested_closure_storage_name`],
    /// [`mojito_symbol::symbol::nested_check_name`]) that the program still
    /// holds. None once each body is lifted, as only the body declaring a
    /// closure names it. A declaration no lowering reaches is not lifted and
    /// keeps its name.
    pub(crate) fn unlifted_names(&self, ctx: &Context) -> Vec<String> {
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
                CheckedStmtOp::Def(def) => Some((statement.syntax_id, def)),
                _ => None,
            })
            .flat_map(|(syntax, def)| {
                let storage = def.storage.as_ref();
                let typed = storage.is_some_and(|storage| storage.uses.is_some());
                let named = def.symbol != def.name;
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

/// The nodes of one body, in source preorder: its statements' and its
/// defaults', and those of every declaration nested in them.
struct BodyNodes {
    expressions: Vec<CheckedNodeId>,
    statements: Vec<CheckedStmtId>,
}

/// One body the check checked, as its lift reads it.
struct Body {
    statements: Vec<CheckedStmtId>,
    /// Its declaration's parameter defaults, by parameter name.
    defaults: Vec<(String, CheckedNodeId)>,
    /// The symbol it lowers to, which its nested declarations are named
    /// under.
    symbol: String,
    /// The binders in scope at its root: a function's own, a method's or
    /// default wrapper's struct's and then its own, a trait default's trait's
    /// and then its own, none at module scope.
    scope: BinderScope,
}

impl Body {
    /// The body of `unit`; `None` for a member the struct synthesizes, or a
    /// unit naming no declaration of `tables`.
    fn of(
        ctx: &Context,
        tables: &CheckedTables,
        sites: &SiteTypes<'_>,
        unit: LoweringUnit<'_>,
    ) -> Option<Self> {
        let outside = BinderScope::new(ctx);
        let in_struct = |module: &Option<String>, declaration: &str| {
            let list = sites.generic_parameters.get(&GenericSite::Struct {
                module: module.clone(),
                declaration: declaration.to_string(),
            });
            outside.with(ctx, &TableParams::of_recorded(ctx, list.copied()).list(ctx))
        };
        Some(match unit {
            LoweringUnit::Function { root } => {
                let def = tables.def(root)?;
                Self {
                    statements: def.body.clone(),
                    defaults: defaults(&def.params),
                    symbol: def.symbol.clone(),
                    scope: outside.with(ctx, &def.signature.param_list(ctx)),
                }
            }
            LoweringUnit::Method { root, member, .. } => {
                let node = tables.statement(root)?;
                let CheckedStmtOp::Struct(declaration) = &node.op else {
                    return None;
                };
                let method = declaration.methods.get(member)?;
                Self {
                    statements: method.body.clone(),
                    defaults: defaults(&method.params),
                    symbol: method.symbol.clone(),
                    scope: in_struct(&node.module, &declaration.name)
                        .with(ctx, &method.signature.param_list(ctx)),
                }
            }
            LoweringUnit::TraitMember { root, member, .. } => {
                let CheckedStmtOp::Trait(declaration) = &tables.statement(root)?.op else {
                    return None;
                };
                let method = declaration.methods.get(member)?;
                Self {
                    statements: (method.default.as_ref())
                        .map_or_default(|default| default.body.clone()),
                    defaults: defaults(&method.params),
                    symbol: method.symbol.clone(),
                    // A default is its trait's method, enclosed by the
                    // trait's `_Self` binder, as a struct's method is by its
                    // struct's parameters.
                    scope: outside
                        .with(ctx, &TraitDeclaration::self_list(ctx, &declaration.name))
                        .with(ctx, &method.signature.param_list(ctx)),
                }
            }
            LoweringUnit::Wrapper { wrapper, index, .. } => Self {
                statements: tables.wrapper_roots(index).to_vec(),
                defaults: Vec::new(),
                symbol: wrapper.lowered_name.clone(),
                scope: in_struct(&wrapper.module, &wrapper.declaration)
                    .with(ctx, &wrapper.signature.param_list(ctx)),
            },
            LoweringUnit::Constant { root } => Self {
                statements: vec![root],
                defaults: Vec::new(),
                symbol: mojito_symbol::symbol::MODULE_INITIALIZER.to_string(),
                scope: outside,
            },
            LoweringUnit::Destructor { .. }
            | LoweringUnit::FieldwiseConstructor { .. }
            | LoweringUnit::CopyConstructor { .. }
            | LoweringUnit::MoveConstructor { .. } => return None,
        })
    }

    /// Every node the walk reaches from it.
    fn nodes(&self, tables: &CheckedTables) -> BodyNodes {
        let mut nodes = BodyNodes {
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
        tables.walk(&self.statements, &mut visit);
        for (_, default) in &self.defaults {
            tables.walk_expression(*default, &mut visit);
        }
        nodes
    }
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
#[derive(Clone)]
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
}

impl BinderScope {
    /// The scope of no declaration.
    fn new(ctx: &Context) -> Self {
        Self {
            declarations: ParamList::new(ctx),
            applied: ParamList::new(ctx),
            loop_bindings: Vec::new(),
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
            ..self.clone()
        }
    }

    /// The reference to the body `symbol` declared here, its generator
    /// applied to the binders it closes over, origins erased and each
    /// once, as the elaborator binds a nested body's enclosing binders.
    fn reference(&self, ctx: &Context, symbol: &str) -> FunctionReference {
        let mut seen = HashSet::new();
        FunctionReference {
            symbol: SymbolRef::new(symbol),
            arguments: (self.applied.params(ctx).instance_params())
                .filter(|param| seen.insert(param.param_id()))
                .map(|param| param.own_argument(ctx))
                .collect(),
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

/// What the lift of one body ([`ClosureLift`]) collects, by the statement
/// node of each nested declaration.
struct Collector<'t> {
    ctx: &'t Context,
    tables: &'t CheckedTables,
    found: Vec<(CheckedStmtId, Lifted)>,
    /// The lifted reference to each capture-free nested body, by its
    /// check-time symbol ([`mojito_symbol::symbol::nested_check_name`]).
    references: HashMap<String, FunctionReference>,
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
    /// Collect the uses of the closures of a declaration lowered as
    /// `symbol`, whose body is `body` and whose parameter defaults are
    /// `defaults` (by parameter name), declared where `scope` is in scope,
    /// with `registry` the storage type of each closure registered around
    /// it.
    fn declaration(
        &mut self,
        body: &[CheckedStmtId],
        defaults: &[(String, CheckedNodeId)],
        symbol: &str,
        scope: &BinderScope,
        registry: &HashMap<OwnerId, AstType>,
    ) -> Result<(), String> {
        self.body(body, symbol, scope, registry)?;
        // A default's lambdas are a scope of their own, the function its
        // default is lifted to, which registers none of the body's
        // closures.
        for (parameter, default) in defaults {
            let sites = self
                .tables
                .lifted_lambda_defs(self.ctx, *default)
                .into_iter()
                .map(|node| NestedDefSite {
                    node,
                    loops: Vec::new(),
                })
                .collect();
            self.scope(
                sites,
                &mojito_symbol::symbol::lifted_default_name(symbol, parameter),
                scope,
                &HashMap::new(),
            )?;
        }
        Ok(())
    }

    /// Collect the uses of the declarations of the lexical scope whose
    /// statement nodes are `ids`, in the body lowered as `parent`
    /// ([`Self::scope`]). The lambdas of an expression the check lifted are
    /// a scope of their own, the function it is lifted to, which registers
    /// none of the body's closures and sees the binders in scope where the
    /// expression is spelled.
    fn body(
        &mut self,
        ids: &[CheckedStmtId],
        parent: &str,
        scope: &BinderScope,
        registry: &HashMap<OwnerId, AstType>,
    ) -> Result<(), String> {
        let mut sites = Vec::new();
        let mut lifted = Vec::new();
        let ctx = self.ctx;
        self.tables
            .find_nested_defs(ctx, ids, &mut Vec::new(), &mut sites, &mut lifted);
        self.scope(sites, parent, scope, registry)?;
        for site in lifted {
            let sites = self
                .tables
                .lifted_lambda_defs(ctx, site.node)
                .into_iter()
                .map(|node| NestedDefSite {
                    node,
                    loops: site.loops.clone(),
                })
                .collect();
            let applied = self.lifted_parameters(site.node, scope);
            self.scope(
                sites,
                &site.function,
                &scope.applying(ctx, &applied),
                &HashMap::new(),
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

    /// Collect the uses of the declarations `sites` one lexical scope of
    /// the body lowered as `parent` makes, where `scope` is in scope and
    /// `inherited` registers the enclosing scopes' closures, then those
    /// nested in each: every declaration of the scope is registered before
    /// any body is entered, and a closure's storage refers only to those
    /// registered before it. Each is named under `parent`, a spelling the
    /// scope declares more than once by its ordinal among them.
    fn scope(
        &mut self,
        sites: Vec<NestedDefSite>,
        parent: &str,
        scope: &BinderScope,
        inherited: &HashMap<OwnerId, AstType>,
    ) -> Result<(), String> {
        let tables = self.tables;
        let mut registry = inherited.clone();
        let sites: Vec<(&CheckedDef, Vec<LoopIndex>, CheckedStmtId)> = sites
            .into_iter()
            .filter_map(|site| {
                let def = tables.def(site.node)?;
                Some((def, site.loop_indices(self.ctx, tables), site.node))
            })
            .collect();
        let mut spellings = HashMap::<&str, usize>::new();
        for (def, _, _) in &sites {
            *spellings.entry(def.name.as_str()).or_default() += 1;
        }
        let mut ordinals = HashMap::<&str, usize>::new();
        let mut bodies = Vec::with_capacity(sites.len());
        for (def, loops, node) in &sites {
            let name = def.name.as_str();
            let symbol = if spellings[name] > 1 {
                let ordinal = ordinals.entry(name).or_default();
                *ordinal += 1;
                mojito_symbol::symbol::nested_lifted_declaration_name(parent, name, *ordinal - 1)
            } else {
                mojito_symbol::symbol::nested_lifted_name(parent, name)
            };
            let in_scope = scope.with(self.ctx, &LoopIndex::list(self.ctx, loops));
            if let Some(statement) = tables.statement(*node) {
                self.references.insert(
                    mojito_symbol::symbol::nested_check_name(statement.syntax_id),
                    in_scope.reference(self.ctx, &symbol),
                );
            }
            let uses = (def.storage.as_ref()).map_or(Ok(None), |storage| {
                closure_uses(
                    (self.ctx, tables),
                    def,
                    storage,
                    &mojito_symbol::symbol::closure_storage_name(&symbol),
                    &in_scope,
                    &registry,
                )
            })?;
            if let Some(uses) = &uses
                && let Some(binding) = tables
                    .statement(*node)
                    .and_then(|statement| statement.binding)
            {
                let ctx = self.ctx;
                let name = mojito_symbol::symbol::closure_storage_name(&symbol);
                let own = own_arguments(ctx, uses.binders);
                registry.insert(binding, AstType(application(ctx, &name, own)));
            }
            // A body that is its storage's method declares what is nested
            // in it under the method's symbol, as an ordinary method does.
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
            bodies.push((body, applied));
            self.found.push((*node, Lifted { symbol, uses }));
        }
        for ((def, loops, _), (body, applied)) in sites.into_iter().zip(bodies) {
            let enclosing = scope.with_loops(self.ctx, &loops);
            let enclosing = match applied {
                Some(applied) => enclosing.applying(self.ctx, &applied),
                None => enclosing,
            };
            self.declaration(
                &def.body,
                &defaults(&def.params),
                &body,
                &enclosing.with(self.ctx, &def.signature.param_list(self.ctx)),
                &registry,
            )?;
        }
        Ok(())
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
    let mut uses = binder_uses(ctx, tables, def, in_scope);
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
/// nested in it, as upstream's `usesFromAbove` covers nested ops. The
/// closure's own parameters shadow the enclosing binders they spell.
fn binder_uses(
    ctx: &Context,
    tables: &CheckedTables,
    def: &CheckedDef,
    in_scope: &BinderScope,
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
                types.extend(
                    [&expression.ty, &expression.place_ty, &expression.binding_ty]
                        .into_iter()
                        .flatten(),
                );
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
struct NestedReferences(HashMap<String, FunctionReference>);

impl ParameterReplacer for NestedReferences {
    fn try_replace_symbol(
        &self,
        _walk: &mut Replacing<'_, Self>,
        symbol: &str,
        arguments: &[PayloadTyArg],
    ) -> Replaced<(String, Vec<PayloadTyArg>)> {
        Ok(self.0.get(symbol).map(|lifted| {
            let own = arguments.iter().skip(lifted.arguments.len());
            let arguments = lifted.arguments.iter().chain(own).cloned().collect();
            (lifted.symbol.to_string(), arguments)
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

    #[test]
    fn a_body_naming_anothers_lifted_closure_is_found() {
        let ctx = &Context::new();
        let name = mojito_symbol::symbol::nested_closure_storage_name(SyntaxId(7));
        let uses = CheckedClosureUses {
            binders: None,
            parameters: None,
        };
        assert_eq!(
            closure_and_reader(ctx, &name, Some(uses)).unlifted_names(ctx),
            [name.clone()]
        );
        assert!(
            (closure_and_reader(ctx, &name, None).unlifted_names(ctx)).is_empty(),
            "a closure that was not lifted keeps its name"
        );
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
            binding_ty: None,
            category: ValueCategory::Value,
            binding: None,
            effects: EffectFacts::default(),
            comprehension_bindings: Vec::new(),
        });
        CheckedProgram::installed(
            tables,
            DeclarationSites::default(),
            Default::default(),
            Default::default(),
            None,
        )
    }
}
