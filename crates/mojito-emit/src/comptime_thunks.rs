//! The compile-time expressions of a body: what its local `comptime`
//! bindings denote, and the functions lifted for the elaborator to run.
//!
//! Upstream's parser gives a local alias its value attribute
//! (`lit.alias.decl`), and a call inside a parameter expression the
//! generator it applies. Here the check names each expression it lifts
//! (`$comptime$<owner>$c<k>`), and the emitter builds the function that name
//! applies beside its owner's. The body's walk takes each binding and each
//! function where it reaches the statement or the expression that holds it
//! ([`ComptimeThunks::take_statement`], [`ComptimeThunks::take_expression`]),
//! and the declaration pass takes a whole body's before any body is emitted
//! ([`ComptimeThunks::declared`]).

use mojito_checked::ast_type::{AstType, TableParam};
use mojito_dialect::kgen::param::domain::holds_value;
use mojito_dialect::kgen::param::operator::{self, infix};
use mojito_dialect::kgen::param::{ParamKey, list};
use mojito_dialect::kgen::param_list::ParamList;
use mojito_dialect::kgen::types::SimdWidthSlot;
use pliron::context::Context;
use pliron::printable::Printable;
use std::collections::HashSet;

use mojito_ast::ast::{InfixOp, PrefixOp};
use mojito_checked::checked::{
    CheckedExpr, CheckedNodeId, CheckedOp, CheckedStmt, CheckedStmtId, CheckedStmtOp,
    CheckedTables, ComptimeIteration, ImplicitOp, WalkResult, Walked,
};
use mojito_checked::closure_uses::LoopIndex;
use mojito_common::owner::OwnerId;
use mojito_symbol::symbol::{LiftedOwner, lifted_owner};

use crate::binders::{EnclosingBinders, comptime_binding_value};
use crate::declare::LiftedThunk;

/// What one body's compile-time expressions denote, and the functions the
/// body lifts for them, each under the name the check gave it and over the
/// binders its application names, as far as its walk has reached.
///
/// A body lifts:
///
/// - an expression the check lifted from a `comptime if` leaf, a type or a
///   parameter argument, or a local `comptime` value (`h(L[0])`, `y >= 1.5`);
/// - a `comptime for`'s spelled `__iter__()` call
///   (`ComptimeIteration::initial`);
/// - a local `comptime` binding of a display (`comptime L = [n, n + 1]`),
///   which has no run-time form, lifted once under the name the check gave
///   its sequence, for the loop headers over its name and the reads of an
///   element or the length.
///
/// No op names such a function on its own: every branch, loop header, and
/// parameter constant carries the check's expression, whose applications
/// the elaborator demands and runs.
#[derive(Default)]
pub struct ComptimeThunks {
    /// The function the body is of, whose own application a node in it
    /// never denotes ([`Self::application`]).
    owner: String,
    /// The functions the body lifts that are not emitted yet, in the order
    /// the walk reaches them ([`Self::take_requests`]).
    requests: Vec<ThunkRequest>,
    /// The name of every function requested, each once.
    requested: HashSet<String>,
    /// The body's local display bindings, in declaration order.
    displays: Vec<DisplayBinding>,
    /// The body's local bindings that denote no parameter expression, the
    /// displays among them, in declaration order: a function that reads one
    /// begins by binding it ([`ThunkRequest::prologue`]).
    evaluated: Vec<EvaluatedBinding>,
    /// The body's local bindings of a parameter expression, and its
    /// `comptime for` variables ([`Self::bound_value`]).
    bound_values: Vec<(OwnerId, ParamKey)>,
    /// The binders in scope where the walk stands: the owner's, then those
    /// in each `comptime for` loop entered, innermost last.
    scopes: Vec<EnclosingBinders>,
}

/// A local `comptime` binding of a display the elaborator evaluates
/// (`comptime L = [n, n + 1]`). It has no run-time form where it is bound:
/// a crossing builds it in place (`materialize[L]()`).
#[derive(Clone)]
pub struct DisplayBinding {
    pub owner: OwnerId,
    pub name: String,
    /// The display, under its consumer's uses.
    pub value: CheckedNodeId,
}

/// One lifted expression: the function's name, the node of the expression
/// it returns at `ty`, and the binders in scope there.
pub struct ThunkRequest {
    pub name: String,
    pub node: CheckedNodeId,
    pub binders: EnclosingBinders,
    pub ty: AstType,
    /// The evaluated bindings declared before the expression.
    evaluated: Vec<EvaluatedBinding>,
}

/// A local binding that denotes no parameter expression: its owner, and
/// the statement a function that reads it lowers in its prologue.
#[derive(Clone)]
struct EvaluatedBinding {
    owner: OwnerId,
    statement: CheckedStmtId,
}

impl ComptimeThunks {
    /// The state of the body of the function `owner`, whose declaration binds
    /// `binders`, before its first statement.
    pub fn new(owner: &str, binders: &EnclosingBinders) -> Self {
        Self {
            scopes: vec![binders.clone()],
            ..Self::of_expression(owner)
        }
    }

    /// Take what `statement`, a live one where `binders` are in scope, binds
    /// and lifts, its suites' statements apart: a `comptime` binding, with what
    /// it denotes when `resolved`, then the function of each application its
    /// expressions make.
    ///
    /// A closure a lifted function declares binds each `comptime` of its own as
    /// that function does, as an ordinary value ([`EnclosingBinders::lifted`]).
    ///
    /// # Errors
    ///
    /// A display whose sequence is no application over the binders in scope,
    /// which the check never records.
    pub fn take_statement(
        &mut self,
        ctx: &Context,
        (tables, resolved): (&CheckedTables, bool),
        statement: &CheckedStmt,
        binders: &EnclosingBinders,
    ) -> Result<(), String> {
        if matches!(statement.op, CheckedStmtOp::Comptime { .. }) && !binders.lifted {
            self.bind_comptime(ctx, (tables, resolved), statement, binders)?;
        }
        // A `comptime for`'s iterator starts with its iteration's initial
        // application, reached at the construction spelled for the iterable.
        let initial = match &statement.op {
            CheckedStmtOp::ComptimeFor {
                iter,
                iteration: Some(iteration),
                ..
            } => Some((tables.core(*iter), iteration.initial.key())),
            _ => None,
        };
        let found = lifted_applications(initial, |visit| {
            tables.walk(std::slice::from_ref(&statement.id), visit);
        });
        self.request_applications(ctx, tables, found);
        Ok(())
    }

    /// Take the function of each application the expression of node `node`,
    /// one a statement evaluates, makes.
    pub fn take_expression(&mut self, ctx: &Context, tables: &CheckedTables, node: CheckedNodeId) {
        let found = lifted_applications(None, |visit| tables.walk_expression(node, visit));
        self.request_applications(ctx, tables, found);
    }

    /// Enter the body of the `comptime for` of `variable` over `iteration`,
    /// which sees `inner`: the variable is an alias of the element over the
    /// iterator, which the body's parameter arguments and the functions lifted
    /// in it read.
    pub fn enter_loop(
        &mut self,
        (variable, iteration): (Option<OwnerId>, &ComptimeIteration),
        inner: &EnclosingBinders,
    ) {
        self.bound_values
            .extend(variable.map(|owner| (owner, iteration.next_value.key())));
        self.scopes.push(inner.clone());
    }

    /// Leave the `comptime for` body entered last.
    pub fn leave_loop(&mut self) {
        self.scopes.pop();
    }

    /// The functions requested since the last call, in order.
    pub fn take_requests(&mut self) -> Vec<ThunkRequest> {
        std::mem::take(&mut self.requests)
    }

    /// The functions the body of the function `owner`, whose statements are
    /// `body` and whose declaration binds `binders`, lifts, in the order its
    /// walk takes them: what a declaration made before any body is lowered
    /// takes of each. What a local binding denotes, no declaration reads.
    ///
    /// # Errors
    ///
    /// As [`Self::take_statement`].
    pub fn declared(
        ctx: &Context,
        tables: &CheckedTables,
        body: &[CheckedStmtId],
        owner: &str,
        binders: &EnclosingBinders,
    ) -> Result<Vec<LiftedThunk>, String> {
        let mut thunks = Self::new(owner, binders);
        thunks.declare_suite(ctx, tables, body, binders)?;
        Ok(thunks
            .requests
            .into_iter()
            .map(|request| LiftedThunk {
                name: request.name,
                node: request.node,
                binders: request.binders,
                ty: request.ty,
            })
            .collect())
    }

    /// Those of the function `owner` lifted for one expression, which lifts
    /// none of its own: it computes the bindings its body begins with, and
    /// every other application its expression makes is its owner's.
    pub fn of_expression(owner: &str) -> Self {
        Self {
            owner: owner.to_string(),
            ..Self::default()
        }
    }

    /// The expression the local `comptime` binding or `comptime for`
    /// variable `owner` denotes.
    pub fn bound_value(&self, owner: OwnerId) -> Option<ParamKey> {
        comptime_binding_value(&self.bound_values, owner)
    }

    /// The display the local binding `owner` is, if it is one.
    pub fn display(&self, owner: OwnerId) -> Option<&DisplayBinding> {
        self.displays.iter().find(|display| display.owner == owner)
    }

    /// The display bindings the expression of node `node` reads by name, in
    /// declaration order, with the ones those displays read in turn.
    pub fn displays_read(
        &self,
        tables: &CheckedTables,
        node: CheckedNodeId,
    ) -> Vec<DisplayBinding> {
        if self.displays.is_empty() {
            return Vec::new();
        }
        let mut read = bindings_read(tables, node);
        let mut found = Vec::new();
        for display in self.displays.iter().rev() {
            if read.contains(&display.owner) {
                read.extend(bindings_read(tables, display.value));
                found.push(display.clone());
            }
        }
        found.reverse();
        found
    }

    /// The parameter expression the check lifted `node` to: the application
    /// of the function this body lifts for it, or an expression that applies
    /// one (`lt(4, h(n))`). `None` inside that function, which computes the
    /// expression.
    pub fn application(&self, ctx: &Context, node: &CheckedExpr) -> Option<ParamKey> {
        match &node.op {
            CheckedOp::ParamConstant {
                value,
                lifted: Some(_),
                ..
            } => self.applied(ctx, value.key()),
            _ => None,
        }
    }

    /// The parameter expression node `id` of `tables` is over `binders`, through the shared typed builder: names resolve here, and
    /// operator semantics and canonical form are [`operator`]'s. A
    /// lifted expression's constant, under its consumer's uses, is its
    /// expression, carrying the application. `None` for an expression the
    /// parameter domain does not express.
    pub fn denotation(
        &self,
        ctx: &Context,
        tables: &CheckedTables,
        id: CheckedNodeId,
        binders: &EnclosingBinders,
    ) -> Option<ParamKey> {
        // A literal's materialization denotes the literal's value.
        let core = tables.expression(tables.core(id))?;
        let CheckedOp::ParamConstant {
            value,
            lifted: Some(operand),
            ..
        } = &core.op
        else {
            return self.operation(ctx, tables, core, None, binders);
        };
        let node = tables.expression(tables.core(*operand))?;
        self.operation(ctx, tables, node, Some(value.key()), binders)
    }

    /// Take what each live statement of `statements` lifts where `binders` are
    /// in scope ([`Self::take_statement`]), and those of the suites it builds.
    fn declare_suite(
        &mut self,
        ctx: &Context,
        tables: &CheckedTables,
        statements: &[CheckedStmtId],
        binders: &EnclosingBinders,
    ) -> Result<(), String> {
        for statement in
            (tables.live_statements(ctx, statements).iter()).filter_map(|id| tables.statement(*id))
        {
            match &statement.op {
                CheckedStmtOp::Def(_) | CheckedStmtOp::Struct(_) | CheckedStmtOp::Trait(_) => {}
                CheckedStmtOp::ComptimeFor {
                    iteration: Some(iteration),
                    body,
                    ..
                } => {
                    self.take_statement(ctx, (tables, false), statement, binders)?;
                    let index = LoopIndex::of(ctx, iteration, statement.binding);
                    let inner = binders.with_loops(ctx, &[index]);
                    self.enter_loop((statement.binding, iteration), &inner);
                    self.declare_suite(ctx, tables, body, &inner)?;
                    self.leave_loop();
                }
                op => {
                    self.take_statement(ctx, (tables, false), statement, binders)?;
                    for body in op.lowered_bodies(ctx) {
                        self.declare_suite(ctx, tables, body, binders)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Record what the `comptime` binding `statement` is.
    ///
    /// A display is lifted. A binding the check bound to an application
    /// (`comptime s = label(3)`) is that application at each read, as
    /// upstream's alias is. A binding of a parameter expression (`comptime k
    /// = n + 1`) is the expression over the binders it denotes, and any
    /// other (`comptime t = (L[0], L[1])`) is evaluated again by each
    /// lifted function that reads it.
    fn bind_comptime(
        &mut self,
        ctx: &Context,
        (tables, resolved): (&CheckedTables, bool),
        statement: &CheckedStmt,
        binders: &EnclosingBinders,
    ) -> Result<(), String> {
        let CheckedStmtOp::Comptime {
            name,
            value,
            denotes,
            display,
            ..
        } = &statement.op
        else {
            return Ok(());
        };
        let Some(owner) = statement.binding else {
            return Ok(());
        };
        let value = tables.held(*value);
        let Some(node) = tables.expression(value) else {
            return Ok(());
        };
        let evaluated = EvaluatedBinding {
            owner,
            statement: statement.id,
        };
        if let Some(sequence) = display {
            let Some(ty) = node.ty else {
                return Ok(());
            };
            let request =
                self.display_request(ctx, name, (value, ty), (sequence.key(), binders))?;
            self.push_request(request);
            self.evaluated.push(evaluated);
            self.displays.push(DisplayBinding {
                owner,
                name: name.clone(),
                value,
            });
            return Ok(());
        }
        // An alias of a display binding (`comptime A = L`) is another name
        // of it, which the check binds to the display's own owner.
        if matches!(node.op, CheckedOp::Identifier(..)) && self.display(owner).is_some() {
            return Ok(());
        }
        if !resolved {
            return Ok(());
        }
        match denotes
            .map(TableParam::key)
            .or_else(|| self.bound_expression(ctx, tables, node, binders))
        {
            Some(denoted) => self.bound_values.push((owner, denoted)),
            None => self.evaluated.push(evaluated),
        }
        Ok(())
    }

    /// The parameter expression a binding of `node` denotes to the
    /// functions lifted after it.
    fn bound_expression(
        &self,
        ctx: &Context,
        tables: &CheckedTables,
        node: &CheckedExpr,
        binders: &EnclosingBinders,
    ) -> Option<ParamKey> {
        // An `Int` or a `Bool` read off a display binding (`comptime e =
        // L[1]`), or one the check lifted (`comptime b = n > 2`).
        if let Some(application) = self.application(ctx, node) {
            return Some(application);
        }
        // A literal a vector annotation splats (`comptime v: SIMD[DType.int32,
        // 4] = 1`) is its materialized slot, never the scalar it spells.
        let splat = matches!(
            &node.op,
            CheckedOp::Implicit {
                op: ImplicitOp::Materialize { target, .. },
                ..
            } if target
                .simd_slots(ctx)
                .is_some_and(|vector| !matches!(vector.width, SimdWidthSlot::Known(..=1)))
        );
        if splat || !self.displays_read(tables, node.id).is_empty() {
            return None;
        }
        self.denotation(ctx, tables, node.id, binders)
    }

    /// The function the check named in `sequence`, the application of the
    /// display `value` to the binders in scope at its binding `name`, which
    /// a type or a parameter argument that reads an element or the length
    /// carries. Its parameters are the binders the application names, in its
    /// argument order.
    fn display_request(
        &self,
        ctx: &Context,
        name: &str,
        (value, ty): (CheckedNodeId, AstType),
        (sequence, binders): (ParamKey, &EnclosingBinders),
    ) -> Result<ThunkRequest, String> {
        let Some((function, args)) = sequence.application(ctx) else {
            return Err(format!(
                "comptime display `{name}` denotes `{}`, not an application",
                sequence.disp(ctx)
            ));
        };
        let declarations =
            arguments_declared(ctx, args, &[&binders.declarations]).map_err(|argument| {
                format!(
                    "comptime display `{name}` is applied to `{}`, which is no binder in scope",
                    argument.disp(ctx)
                )
            })?;
        Ok(self.request(function, value, ty, (declarations, binders)))
    }

    /// The function `name` lifted for node `node`, which declares
    /// `declarations` out of the binders `scope`.
    fn request(
        &self,
        name: &str,
        node: CheckedNodeId,
        ty: AstType,
        (declarations, scope): (ParamList, &EnclosingBinders),
    ) -> ThunkRequest {
        ThunkRequest {
            name: name.to_string(),
            node,
            binders: EnclosingBinders {
                declarations,
                comptime_bindings: self.bound_values.clone(),
                lifted: true,
                ..scope.clone()
            },
            ty,
            evaluated: self.evaluated.clone(),
        }
    }

    fn push_request(&mut self, request: ThunkRequest) {
        self.requested.insert(request.name.clone());
        self.requests.push(request);
    }

    /// Request the function of each expression among `found` the check lifted
    /// by name, the operand of a parameter constant
    /// ([`CheckedOp::ParamConstant`]'s `lifted`): a type or a parameter
    /// argument, or a local `comptime` value, that computes an `Int` or a
    /// `Bool` some way the parameter domain does not express. The function's
    /// parameters are the binders the application names, in its argument
    /// order, out of the narrowest scope that declares them all; it reads
    /// every local `comptime` binding made so far. An application inside a
    /// nested `def` or closure is that declaration's, which reads the
    /// bindings of its own body.
    fn request_applications(
        &mut self,
        ctx: &Context,
        tables: &CheckedTables,
        found: Vec<(CheckedNodeId, ParamKey)>,
    ) {
        for (node, application) in found {
            let Some(node) = tables.expression(node) else {
                continue;
            };
            let Some((function, args)) = application.application(ctx) else {
                continue;
            };
            // A call the check applied by the callee's own name lifts
            // nothing.
            let lifted = lifted_owner(function)
                .is_some_and(|owner| !matches!(owner, LiftedOwner::Default { .. }));
            if !lifted || self.requested.contains(function) {
                continue;
            }
            // A display constant's function returns the display at its own
            // type, whatever list the application denotes.
            let applied =
                holds_value(ctx, application.ty(ctx)).then_some(AstType(application.ty(ctx)));
            let Some(ty) = applied.or(node.ty) else {
                continue;
            };
            // A callable binder is an argument like any other value binder:
            // the function takes it as a parameter and calls its constant.
            let declared = |scope: &EnclosingBinders| {
                arguments_declared(ctx, args, &[&scope.declarations, &scope.callables]).ok()
            };
            let Some((scope, declarations)) = self
                .scopes
                .iter()
                .filter_map(|scope| Some((scope, declared(scope)?)))
                .min_by_key(|(scope, _)| scope.declarations.len())
            else {
                continue;
            };
            let request = self.request(function, node.id, ty, (declarations, scope));
            self.push_request(request);
        }
    }

    /// `application`, unless it applies the function the body is of.
    fn applied(&self, ctx: &Context, application: ParamKey) -> Option<ParamKey> {
        let own =
            (application.application(ctx)).is_some_and(|(function, _)| function == self.owner);
        (!own).then_some(application)
    }

    /// [`Self::denotation`] of `node`, which the check lifted as `lifted`
    /// when it is set.
    fn operation(
        &self,
        ctx: &Context,
        tables: &CheckedTables,
        node: &CheckedExpr,
        lifted: Option<ParamKey>,
        binders: &EnclosingBinders,
    ) -> Option<ParamKey> {
        // A compile-time query the check recorded (`Self.Ts.length`, a
        // `comptime for` index) is its parameter expression.
        if let CheckedOp::ParamConstant { value, .. } = &node.op {
            return Some(value.key());
        }
        if let Some(value) = lifted.and_then(|lifted| self.applied(ctx, lifted)) {
            return Some(value);
        }
        let operand = |id| self.operand(ctx, tables, id, binders);
        match &node.op {
            CheckedOp::Int(value) => Some(ParamKey::int_literal(ctx, value)),
            // A binder, or a local `comptime` binding of an expression over
            // them, which a lifted function's binders carry.
            CheckedOp::Identifier(name, _) => binders.value(ctx, name, false).or_else(|| {
                let owner = node.binding?;
                binders
                    .comptime_value(owner)
                    .or_else(|| self.bound_value(owner))
            }),
            CheckedOp::Member { object, field, .. }
                if tables.expression(*object).is_some_and(|object| {
                    matches!(&object.op, CheckedOp::Identifier(name, _)
                        if name == "Self")
                }) =>
            {
                binders.value(ctx, field, true)
            }
            CheckedOp::Prefix(PrefixOp::Neg, value, ..) => {
                operator::negation(ctx, operand(*value)?).ok()
            }
            CheckedOp::Infix(
                op @ (InfixOp::Add
                | InfixOp::Sub
                | InfixOp::Mul
                | InfixOp::FloorDiv
                | InfixOp::Mod
                | InfixOp::Pow
                | InfixOp::Shl),
                left,
                right,
                ..,
            ) => infix(ctx, *op, operand(*left)?, operand(*right)?).ok(),
            _ => None,
        }
    }

    /// [`Self::denotation`] of an operator's operand, after the conversion
    /// the check recorded on it: a `SIMDLength` converted to a vector
    /// beside a scalar is its lane count (`2 * w`).
    fn operand(
        &self,
        ctx: &Context,
        tables: &CheckedTables,
        id: CheckedNodeId,
        binders: &EnclosingBinders,
    ) -> Option<ParamKey> {
        let value = self.denotation(ctx, tables, id, binders)?;
        let id = tables.unlifted(id);
        let expression = tables.expression(tables.core(id))?;
        let converts = expression.ty.is_some_and(|ty| ty.is_simd_length(ctx))
            && tables.expression(id).is_some_and(|node| {
                matches!(
                    &node.op,
                    CheckedOp::Implicit {
                        op: ImplicitOp::Construct(conversion),
                        ..
                    } if conversion.ty.is_simd(ctx)
                )
            });
        if !converts {
            return Some(value);
        }
        list::lane_count(ctx, value).ok()
    }
}

impl ThunkRequest {
    /// The statements of the evaluated bindings the expression reads, in
    /// declaration order, which the function begins with: the ones the
    /// expression names, and the ones their values name in turn.
    pub fn prologue(&self, tables: &CheckedTables) -> Vec<CheckedStmtId> {
        let mut read = bindings_read(tables, self.node);
        let mut statements = Vec::new();
        for binding in self.evaluated.iter().rev() {
            if read.contains(&binding.owner) {
                if let Some(CheckedStmtOp::Comptime { value, .. }) =
                    tables.statement(binding.statement).map(|node| &node.op)
                {
                    read.extend(bindings_read(tables, *value));
                }
                statements.push(binding.statement);
            }
        }
        statements.reverse();
        statements
    }
}

/// The parameter of `lists` each of `args`, the arguments of a lifted
/// function's application, reads, with its `where` clauses, in their order.
///
/// # Errors
///
/// The argument that reads none.
fn arguments_declared(
    ctx: &Context,
    args: &[ParamKey],
    lists: &[&ParamList],
) -> Result<ParamList, ParamKey> {
    let mut declared = ParamList::new(ctx);
    for argument in args {
        let own = (lists.iter())
            .map(|list| list.filtered(ctx, |param| param.is_applied(ctx, *argument)))
            .find(|own| !own.is_empty())
            .ok_or(*argument)?;
        declared.extend(own.generator());
    }
    Ok(declared)
}

/// The checked bindings the name nodes at and under node `node` read.
fn bindings_read(tables: &CheckedTables, node: CheckedNodeId) -> HashSet<OwnerId> {
    let mut owners = HashSet::new();
    tables.walk_expression(node, &mut |reached| {
        if let Walked::Expression(node) = reached
            && matches!(node.op, CheckedOp::Identifier(..))
        {
            owners.extend(node.binding);
        }
        WalkResult::Advance
    });
    owners
}

/// The expressions `walk` reaches that the check lifted, nested declarations
/// apart, each with the application it denotes, in order, with the
/// application of `initial` at its node.
///
/// A lifted function returns the value of its constant's operand: the
/// expression under its implicit operations, but for its consumer's uses
/// over the constant.
fn lifted_applications(
    initial: Option<(CheckedNodeId, ParamKey)>,
    walk: impl FnOnce(&mut dyn FnMut(Walked<'_>) -> WalkResult),
) -> Vec<(CheckedNodeId, ParamKey)> {
    let mut found = Vec::new();
    walk(&mut |reached| {
        let Walked::Expression(node) = reached else {
            return WalkResult::SkipBodies;
        };
        if let CheckedOp::ParamConstant {
            value,
            lifted: Some(operand),
            ..
        } = &node.op
        {
            found.push((*operand, value.key()));
        }
        found.extend(initial.filter(|(at, _)| *at == node.id));
        WalkResult::Advance
    });
    found
}
