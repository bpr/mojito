//! The seal: the checked tables composed from the check's emitted nodes.
//!
//! Each emitted node holds the op its syntax gave it at allocation and the
//! facts the check set on it afterwards. The seal composes the two into the op
//! upstream's emitter would have left final: a call's parameters regrouped as
//! its binder laid them out, a subscript's key and a type value's type from
//! their facts, a loop's iteration protocol, a destructuring's per-element
//! extraction, and an augmented store's in-place call from its operands'
//! facts, a store's write effects, a declaration's symbol and signature from
//! its sites, a `match`'s and a `case`'s plan, and the check's desugars
//! spliced into every body. A spelled sugar's position holds its construction.
//! Nodes are numbered post-order, each operand before the op that names it, in
//! the order [`CheckedOp::map_operands`] visits them, but for a compound
//! statement, numbered before its parts. A node reached twice is sealed twice.
//!
//! [`Sealing`] adds to one set of tables through the check, in upstream's
//! order: every declaration first, its bodies empty, and then each body into
//! the declaration that holds it. A body is sealed a statement at a time: a
//! simple statement whole ([`Sealing::statement`]), and a compound one by its
//! parts, each expression and each statement of a suite before the node that
//! names them ([`Sealing::open`], [`Sealing::close`]). A compound statement has
//! its place in the tables from the time it is opened, as upstream's op has
//! while its regions are parsed, and is published there with the parts sealed so
//! far ([`Sealing::publish`]).

use super::{
    EmittedDesugar, EmittedExpr, EmittedNodes, EmittedSlot, EmittedStmt, Unsealed, ValueUse,
    substituted,
};
use crate::ast_type::TableParam;
use crate::checked::{
    CaseSubject, CheckedCommand, CheckedComprehensionClause, CheckedCondition, CheckedDef,
    CheckedExcept, CheckedMatchCase, CheckedMethod, CheckedNodeId, CheckedOp, CheckedParamArg,
    CheckedParameter, CheckedPathRead, CheckedStmt, CheckedStmtId, CheckedStmtOp, CheckedStruct,
    CheckedStructComptime, CheckedTables, CheckedTarget, CheckedTargetKind, CheckedTrait,
    CheckedTraitComptime, CheckedTraitDefault, CheckedTraitMethod, DecidedOp, DeclaredLeaf,
    ImplicitOp, IterationProtocol, MatchPlan, NodeFacts, NodeMap, Outermost, Signatures,
    TransferVerdict, expression_node, implicit_node, implicit_ops, lifted_node, map_params,
    parameter_layout, spelled_construction, statement_node, subscript_argument,
    takes_parameter_index,
};
use crate::steps::StmtPart;
use crate::unit::LoweringUnit;
use mojito_ast::ast::BindingMode;
use mojito_common::token::{SourceSpan, Span, SyntaxId};
use mojito_dialect::kgen::param::order::same_type;
use mojito_dialect::types::PayloadTyArg;
use mojito_symbol::symbol::{LiftedOwner, lifted_owner};
use pliron::context::Context;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

/// The checked tables as the check fills them: every declaration first, then
/// each statement of a body as its check ends.
#[derive(Debug, Default)]
pub struct Sealing {
    /// Held here alone between two steps of a body.
    tables: Arc<CheckedTables>,
    /// The sealed statements of each root, by the root's position.
    roots: std::collections::BTreeMap<usize, Vec<CheckedStmtId>>,
    /// The sealed node of each struct and trait, by module and name.
    owners: std::collections::HashMap<(Option<String>, String), CheckedStmtId>,
    unsealed: Unsealed,
    /// The slots sealed since they were last taken.
    closed: Vec<EmittedSlot>,
}

impl Sealing {
    pub const fn tables(&self) -> &Arc<CheckedTables> {
        &self.tables
    }

    /// The tables, which no emission of a body holds any longer.
    pub fn tables_mut(&mut self) -> &mut CheckedTables {
        unshared(&mut self.tables)
    }

    /// The nodes of the roots sealed so far, in module order.
    pub fn roots(&self) -> Vec<CheckedStmtId> {
        self.roots.values().flatten().copied().collect()
    }

    /// The node of the declaration that is root `position`.
    pub fn root(&self, position: usize) -> Option<CheckedStmtId> {
        self.roots.get(&position)?.first().copied()
    }

    /// The node of the struct or trait `name` of `module`.
    pub fn owner(&self, module: Option<&String>, name: &str) -> Option<CheckedStmtId> {
        self.owners
            .get(&(module.cloned(), name.to_string()))
            .copied()
    }

    /// Seal the declaration emitted at `slot`, root `position`, each of its
    /// bodies empty.
    pub fn declare(&mut self, source: SealSource<'_>, position: usize, slot: CheckedStmtId) {
        let id = self.seal(source, |seal| seal.declaration(slot));
        if let Some(statement) = self.tables.statement(id) {
            let name = match &statement.op {
                CheckedStmtOp::Struct(declaration) => Some(&declaration.name),
                CheckedStmtOp::Trait(declaration) => Some(&declaration.name),
                _ => None,
            };
            if let Some(name) = name {
                self.owners
                    .insert((statement.module.clone(), name.clone()), id);
            }
        }
        self.roots.insert(position, vec![id]);
    }

    /// Seal as root `position` the statements `ids`, one that declares no body
    /// of its own and what the check desugared it to.
    pub fn place_root(&mut self, position: usize, ids: Vec<CheckedStmtId>) {
        self.roots.insert(position, ids);
    }

    /// Hold that the check never entered a body, which [`Self::finish`] refuses.
    pub fn miss_body(&mut self) {
        self.unsealed.miss(None);
    }

    /// Place the sealed statements `ids` as the body `unit` names, in the
    /// declaration that holds it.
    pub fn place_body(&mut self, unit: LoweringUnit<'_>, ids: Vec<CheckedStmtId>) {
        let (root, member) = match unit {
            LoweringUnit::Function { root } => (root, None),
            LoweringUnit::Method { root, member, .. }
            | LoweringUnit::TraitMember { root, member, .. } => (root, Some(member)),
            LoweringUnit::Wrapper { index, .. } => {
                self.tables_mut().set_wrapper_root(index, ids);
                return;
            }
            _ => return,
        };
        let held = self
            .tables_mut()
            .statements
            .get_mut(root.0 as usize)
            .map(|node| &mut node.op);
        match (held, member) {
            (Some(CheckedStmtOp::Def(def)), None) => def.body = ids,
            (Some(CheckedStmtOp::Struct(declaration)), Some(member)) => {
                declaration.methods[member].body = ids;
            }
            (Some(CheckedStmtOp::Trait(declaration)), Some(member)) => {
                if let Some(default) = &mut declaration.methods[member].default {
                    default.body = ids;
                }
            }
            _ => {}
        }
    }

    /// Seal the statement emitted at `slot` whole: one that is no compound
    /// statement, which [`Self::open`] opens.
    pub fn statement(&mut self, source: SealSource<'_>, slot: CheckedStmtId) -> CheckedStmtId {
        self.seal(source, |seal| seal.statement(slot))
    }

    /// Open the compound statement emitted at `slot`, whose node has its place
    /// before its parts are sealed. `None` for any other statement.
    pub fn open(&mut self, source: SealSource<'_>, slot: CheckedStmtId) -> Option<OpenStmt> {
        let op = (source.emitted.statements.get(slot.0 as usize)?.op).as_ref()?;
        if !op.is_compound() {
            return None;
        }
        let id = self.tables_mut().reserve_statement();
        Some(OpenStmt {
            slot,
            node: self.shaped(source, slot, id)?,
            parts: SealedParts::default(),
        })
    }

    /// Read the own node of `open` again: the check has recorded more of it
    /// since it was last read.
    pub fn reshape(&mut self, source: SealSource<'_>, open: &mut OpenStmt) {
        if let Some(node) = self.shaped(source, open.slot, open.node.id) {
            open.node = node;
        }
    }

    /// Put the node of `open` in its place in the tables, as far as its parts are
    /// sealed: any other operand is a missing node.
    pub fn publish(&mut self, open: &OpenStmt) {
        let mut node = open.node.clone();
        node.op = node.op.map_operands(&mut Published(&open.parts));
        self.place(node);
    }

    /// Seal the expression emitted at `slot`, a part of the open statement
    /// `open`.
    pub fn expression(
        &mut self,
        source: SealSource<'_>,
        open: &mut OpenStmt,
        slot: CheckedNodeId,
    ) -> CheckedNodeId {
        let id = self.seal(source, |seal| seal.expression(slot));
        open.parts.expressions.insert(slot, id);
        id
    }

    /// Seal the own node of `open`, each of whose parts is sealed.
    pub fn close(&mut self, open: OpenStmt) -> CheckedStmtId {
        let OpenStmt {
            slot,
            mut node,
            mut parts,
        } = open;
        self.closed.push(EmittedSlot::Statement(slot));
        node.op = node.op.map_operands(&mut parts);
        let id = node.id;
        self.place(node);
        id
    }

    /// The emitted nodes sealed since this was last asked.
    pub fn take_closed(&mut self) -> Vec<EmittedSlot> {
        std::mem::take(&mut self.closed)
    }

    /// The tables, once every body is sealed.
    pub fn finish(mut self) -> Result<Arc<CheckedTables>, Unsealed> {
        if self.unsealed.count > 0 {
            return Err(self.unsealed);
        }
        let roots = self.roots();
        self.tables_mut().set_roots(roots);
        Ok(self.tables)
    }

    /// Whether an occurrence was not sealed, which [`Self::finish`] refuses.
    pub const fn is_incomplete(&self) -> bool {
        self.unsealed.count > 0
    }

    /// The module initializer's statements among the roots sealed.
    pub fn module_initializer(&self) -> Vec<CheckedStmtId> {
        self.tables
            .initializer_among(self.roots.values().flatten().copied())
    }

    /// The node `id` of the statement emitted at `slot`, each operand still the
    /// emitted one.
    fn shaped(
        &mut self,
        source: SealSource<'_>,
        slot: CheckedStmtId,
        id: CheckedStmtId,
    ) -> Option<CheckedStmt> {
        let node = source.emitted.statements.get(slot.0 as usize)?;
        let (op, syntax) = (node.op.as_ref()?, node.at.syntax?);
        let facts = held(node.facts.as_deref());
        let op = self.seal(source, |seal| seal.shape_statement(node, op, facts));
        let at = (node.at.span, node.at.source.clone(), syntax);
        Some(statement_node(id, op, at, facts))
    }

    /// Put `node` in the place its id names.
    fn place(&mut self, node: CheckedStmt) {
        let at = node.id.0 as usize;
        self.tables_mut().statements[at] = node;
    }

    fn seal<R>(&mut self, source: SealSource<'_>, seal: impl FnOnce(&mut Seal<'_>) -> R) -> R {
        let mut walk = Seal {
            ctx: source.ctx,
            emitted: source.emitted,
            signatures: source.signatures,
            tables: unshared(&mut self.tables),
            closed: &mut self.closed,
            unsealed: RefCell::new(std::mem::take(&mut self.unsealed)),
            synthesized: RefCell::new(Vec::new()),
        };
        let sealed = seal(&mut walk);
        self.unsealed = walk.unsealed.into_inner();
        sealed
    }
}

/// A compound statement whose parts are being sealed ([`Sealing::open`]).
#[derive(Debug)]
pub struct OpenStmt {
    slot: CheckedStmtId,
    node: CheckedStmt,
    parts: SealedParts,
}

impl OpenStmt {
    /// Its node as it will be sealed, each operand still the emitted one.
    pub const fn node(&self) -> &CheckedStmt {
        &self.node
    }

    pub const fn node_mut(&mut self) -> &mut CheckedStmt {
        &mut self.node
    }

    /// Hold `id`, the sealed node of the statement emitted at `slot`, a part of
    /// it.
    pub fn hold(&mut self, slot: CheckedStmtId, id: CheckedStmtId) {
        self.parts.statements.insert(slot, id);
    }

    /// Whether `part` is sealed.
    pub fn holds(&self, part: StmtPart) -> bool {
        match part {
            StmtPart::Expression(slot) => self.parts.expressions.contains_key(&slot),
            StmtPart::Statement { id, .. } => self.parts.statements.contains_key(&id),
        }
    }
}

/// The sealed parts of an open statement, by their emitted slots: the
/// [`NodeMap`] from the emitted ones, once each is sealed.
#[derive(Debug, Default)]
struct SealedParts {
    expressions: HashMap<CheckedNodeId, CheckedNodeId>,
    statements: HashMap<CheckedStmtId, CheckedStmtId>,
}

impl NodeMap for SealedParts {
    fn expression(&mut self, slot: CheckedNodeId) -> CheckedNodeId {
        *(self.expressions.get(&slot)).expect("each expression is sealed before its statement")
    }

    fn statement(&mut self, slot: CheckedStmtId) -> CheckedStmtId {
        *(self.statements.get(&slot)).expect("each suite is sealed before its statement")
    }
}

/// The parts of an open statement sealed so far, any other missing.
struct Published<'a>(&'a SealedParts);

impl NodeMap for Published<'_> {
    fn expression(&mut self, slot: CheckedNodeId) -> CheckedNodeId {
        (self.0.expressions.get(&slot)).map_or(CheckedNodeId::MISSING, |id| *id)
    }

    fn statement(&mut self, slot: CheckedStmtId) -> CheckedStmtId {
        (self.0.statements.get(&slot)).map_or(EmittedNodes::MISSING, |id| *id)
    }
}

/// The tables of `tables`, which a debug build asserts no body's slots
/// still hold: a shared one would be copied whole.
fn unshared(tables: &mut Arc<CheckedTables>) -> &mut CheckedTables {
    debug_assert_eq!(Arc::strong_count(tables), 1, "a body holds the tables");
    Arc::make_mut(tables)
}

/// What a seal reads: the check's nodes and declaration sites.
#[derive(Clone, Copy)]
pub struct SealSource<'a> {
    pub ctx: &'a Context,
    pub emitted: &'a EmittedNodes,
    pub signatures: Signatures<'a>,
}

impl SealSource<'_> {
    /// Whether the check desugared the statement emitted at `slot`, whose
    /// desugar's statements stand in its stead.
    pub fn is_desugared(&self, slot: CheckedStmtId) -> bool {
        statement_desugar(self.emitted, slot).is_some()
    }
}

/// The walk of one body, adding to the tables. A [`NodeMap`] from emitted
/// slots to the sealed ids it assigns.
struct Seal<'a> {
    ctx: &'a Context,
    emitted: &'a EmittedNodes,
    signatures: Signatures<'a>,
    tables: &'a mut CheckedTables,
    closed: &'a mut Vec<EmittedSlot>,
    /// The occurrences no emitted node or op holds.
    unsealed: RefCell<Unsealed>,
    /// The callee reads a re-spelled call applies, which no syntax spells,
    /// each named by its placeholder slot ([`Seal::synthesize`]).
    synthesized: RefCell<Vec<SynthesizedMember>>,
}

/// The first placeholder slot of a node the seal allocates for an operand
/// no syntax spells ([`Seal::synthesize`]), above every emitted slot.
const SYNTHESIZED: u32 = u32::MAX / 2;

/// The ordinal a callable field's read derives its identity from the
/// method-call spelling by ([`SyntaxId::derived`]), clear of the ordinals the
/// check derives by.
const FIELD_READ_ORDINAL: u32 = u32::MAX - 75;

/// A member read a re-spelled call applies that no syntax spells: member
/// `field` of the emitted operand `object`, at `at`, with the facts
/// `facts`, as upstream's emitter reads `holder.callback` before it calls
/// it.
#[derive(Clone)]
struct SynthesizedMember {
    object: CheckedNodeId,
    field: String,
    at: SourceSpan,
    facts: NodeFacts,
}

impl NodeMap for Seal<'_> {
    fn expression(&mut self, slot: CheckedNodeId) -> CheckedNodeId {
        if let Some(index) = slot.0.checked_sub(SYNTHESIZED) {
            return self.synthesized_member(index as usize);
        }
        let emitted = self.emitted;
        let Some(node) = emitted.expressions.get(slot.0 as usize) else {
            return self.missing_expression(None);
        };
        let (Some(op), Some(syntax)) = (&node.op, node.at.syntax) else {
            return self.missing_expression(Some(&node.at));
        };
        self.closed.push(EmittedSlot::Expression(slot));
        let facts = held(node.facts.as_deref());
        let made = emitted.value_use(&node.at).construction;
        if let Some(construction) = made.or_else(|| spelled_construction(facts)) {
            // Only a substituted sugar hands its construction off: an
            // emitted slot never reaches the sealed tables as a record.
            if !substituted(op) {
                return self.missing_expression(Some(&node.at));
            }
            let id = self.expression(construction);
            if is_display(op) {
                self.mark_display(id);
            }
            return self.wrap(id, &node.at, facts);
        }
        let bracket_base = self.bracket_base(op);
        let op = self.shape_expression(node, op, facts).map_operands(self);
        let made = self.sealed_displays(emitted.value_use(&node.at));
        let id = CheckedNodeId(self.tables.expressions.len() as u32);
        self.tables.expressions.push(expression_node(
            self.ctx,
            id,
            op,
            (node.at.span, node.at.source.clone(), syntax),
            (facts, &made),
            bracket_base,
        ));
        let ended = &mut self.tables.expressions[id.0 as usize].effects.invalidations;
        emitted.value_use(&node.at).append_written(ended);
        self.wrap(id, &node.at, facts)
    }

    fn statement(&mut self, slot: CheckedStmtId) -> CheckedStmtId {
        self.sealed_statement(slot, true)
    }
}

impl<'a> Seal<'a> {
    /// The statement emitted at `slot`, a declaration whose bodies stay
    /// empty.
    fn declaration(&mut self, slot: CheckedStmtId) -> CheckedStmtId {
        self.sealed_statement(slot, false)
    }

    fn sealed_statement(&mut self, slot: CheckedStmtId, bodies: bool) -> CheckedStmtId {
        let emitted = self.emitted;
        let Some(node) = emitted.statements.get(slot.0 as usize) else {
            return self.missing_statement(None);
        };
        let (Some(op), Some(syntax)) = (&node.op, node.at.syntax) else {
            return self.missing_statement(Some(&node.at));
        };
        self.closed.push(EmittedSlot::Statement(slot));
        let facts = held(node.facts.as_deref());
        let reserved = op.is_compound().then(|| self.tables.reserve_statement());
        let op = match op {
            CheckedStmtOp::Def(def) if !bodies => {
                let mut def = self.shape_def(&node.at, def, facts);
                def.body.clear();
                CheckedStmtOp::Def(Box::new(def)).map_operands(self)
            }
            CheckedStmtOp::Struct(declaration) => {
                CheckedStmtOp::Struct(Box::new(self.structure(&node.at, declaration, bodies)))
            }
            CheckedStmtOp::Trait(declaration) => CheckedStmtOp::Trait(Box::new(
                self.trait_declaration(&node.at, declaration, bodies),
            )),
            op => self.shape_statement(node, op, facts).map_operands(self),
        };
        let id = reserved.unwrap_or_else(|| self.tables.reserve_statement());
        let at = (node.at.span, node.at.source.clone(), syntax);
        self.tables.statements[id.0 as usize] = statement_node(id, op, at, facts);
        id
    }

    /// The placeholder slot naming `member`, which the seal allocates where
    /// an op's operand names it, after its object.
    fn synthesize(&self, member: SynthesizedMember) -> CheckedNodeId {
        let mut synthesized = self.synthesized.borrow_mut();
        synthesized.push(member);
        CheckedNodeId(SYNTHESIZED + (synthesized.len() - 1) as u32)
    }

    /// The sealed node of synthesized member read `index`
    /// ([`Self::synthesize`]).
    fn synthesized_member(&mut self, index: usize) -> CheckedNodeId {
        let Some(member) = self.synthesized.get_mut().get(index).cloned() else {
            return self.missing_expression(None);
        };
        let Some(syntax) = member.at.syntax else {
            return self.missing_expression(Some(&member.at));
        };
        let object = self.expression(member.object);
        let id = CheckedNodeId(self.tables.expressions.len() as u32);
        self.tables.expressions.push(expression_node(
            self.ctx,
            id,
            CheckedOp::Member {
                object,
                field: member.field,
                selected: None,
            },
            (member.at.span, member.at.source.clone(), syntax),
            (&member.facts, self.emitted.value_use(&member.at)),
            None,
        ));
        self.wrap(id, &member.at, &member.facts)
    }

    /// The call the check re-spelled syntax op `op` as, `None` where it
    /// re-spelled nothing. An instance method called through its type is
    /// the method call on its first argument (`List[Int].__len__(xs)` is
    /// `xs.__len__()`, `S.gen[3](s)` is `s.gen[3]()`), and a method-call
    /// spelling of a callable field (`holder.callback(1)`) is the
    /// invocation of the field's read, as upstream's emitter re-spells
    /// both before it emits the call.
    fn respelled(
        &self,
        node: &EmittedExpr,
        op: &CheckedOp,
        facts: &NodeFacts,
    ) -> Option<CheckedOp> {
        let respelled = if let Some(callable) = &facts.field_invocation {
            match op {
                CheckedOp::MethodCall {
                    object,
                    method,
                    args,
                    kwargs,
                    result,
                    selected,
                } => Some(CheckedOp::Invoke {
                    callee: self.synthesize(SynthesizedMember {
                        object: *object,
                        field: method.clone(),
                        // The read is no syntax of its own: it takes an
                        // identity derived from the call's.
                        at: SourceSpan {
                            syntax: node
                                .at
                                .syntax
                                .map(|call| SyntaxId::derived(call, FIELD_READ_ORDINAL)),
                            ..node.at.clone()
                        },
                        facts: NodeFacts {
                            ty: Some(*callable),
                            ..NodeFacts::EMPTY
                        },
                    }),
                    param_args: Vec::new(),
                    args: args.clone(),
                    kwargs: kwargs.clone(),
                    result: *result,
                    selected: selected.clone(),
                }),
                _ => None,
            }
        } else if facts.receiver_from_first_argument {
            match op {
                CheckedOp::MethodCall {
                    method,
                    args,
                    kwargs,
                    result,
                    selected,
                    ..
                } => args
                    .split_first()
                    .map(|(receiver, rest)| CheckedOp::MethodCall {
                        object: *receiver,
                        method: method.clone(),
                        args: rest.to_vec(),
                        kwargs: kwargs.clone(),
                        result: *result,
                        selected: selected.clone(),
                    }),
                CheckedOp::Invoke {
                    callee,
                    param_args,
                    args,
                    kwargs,
                    result,
                    selected,
                } => {
                    let member = self.emitted.expressions.get(callee.0 as usize)?;
                    let (CheckedOp::Member { field, .. }, Some((receiver, rest))) =
                        (member.op.as_ref()?, args.split_first())
                    else {
                        return None;
                    };
                    Some(CheckedOp::Invoke {
                        callee: self.synthesize(SynthesizedMember {
                            object: *receiver,
                            field: field.clone(),
                            at: member.at.clone(),
                            facts: held(member.facts.as_deref()).clone(),
                        }),
                        param_args: param_args.clone(),
                        args: rest.to_vec(),
                        kwargs: kwargs.clone(),
                        result: *result,
                        selected: selected.clone(),
                    })
                }
                _ => None,
            }
        } else {
            return None;
        };
        if respelled.is_none() {
            self.unsealed.borrow_mut().miss(Some(&node.at));
        }
        respelled
    }

    /// Node `id` under the implicit operations its `facts` and its consumer's
    /// use ([`ValueUse`](super::ValueUse)) record, one node per operation,
    /// innermost first ([`implicit_ops`]): the outermost, which the parent's
    /// operand names. An expression its consumer reads as a parameter value is
    /// the operand of that value's constant ([`Self::read_as`],
    /// [`lifted_node`]), which the trailing consumer uses
    /// ([`ImplicitOp::is_consumer_use`]) apply to, as upstream's consumer
    /// borrows or passes the rvalue `kgen.param.constant` produces: the
    /// lifted function returns the value under them.
    fn wrap(&mut self, id: CheckedNodeId, at: &SourceSpan, facts: &NodeFacts) -> CheckedNodeId {
        let ty = self.tables.expressions[id.0 as usize].ty;
        let mut ops = implicit_ops(self.ctx, facts, ty, self.emitted.value_use(at));
        let uses = self.read_as(at, facts).map(|constant| {
            let kept = ops
                .iter()
                .rposition(|op| !op.is_consumer_use())
                .map_or(0, |last| last + 1);
            (constant, ops.split_off(kept))
        });
        let mut outer = self.implicit(id, ops);
        if let Some((value, uses)) = uses {
            let constant = CheckedNodeId(self.tables.expressions.len() as u32);
            let node = lifted_node(constant, value, &self.tables.expressions[outer.0 as usize]);
            self.tables.expressions.push(node);
            outer = self.implicit(constant, uses);
        }
        outer
    }

    /// The parameter value the consumer of the expression at `at`, whose facts
    /// are `facts`, reads it as ([`ValueUse::constant`]), which is made the
    /// outermost parameter constant over the expression's own op and implicit
    /// operations, as upstream's `kgen.param.constant` of a `#pop.apply`
    /// ([`CheckedOp::ParamConstant`]'s `lifted`). `None` too where the
    /// expression is a parameter constant of the value's type, which is that one
    /// constant, as upstream emits it: a lift over it would return the constant
    /// it wraps. A module constant's lifted function still lifts, as every read
    /// of the constant names it, and so does a value of another type, that of an
    /// implicit operation over the constant (a truthiness test's `Bool`).
    ///
    /// [`ValueUse::constant`]: super::ValueUse::constant
    fn read_as(&self, at: &SourceSpan, facts: &NodeFacts) -> Option<TableParam> {
        let value = self.emitted.value_use(at).constant?;
        let same = facts.param_constant().is_some_and(|constant| {
            let types = [constant.key(), value.key()].map(|key| key.ty(self.ctx));
            same_type(self.ctx, types[0], types[1]) && !names_module_constant(self.ctx, value)
        });
        (!same).then_some(value)
    }

    /// Mark the call under node `id`'s implicit operations as a display's
    /// construction
    /// ([`CheckedCallee::display`](crate::checked::CheckedCallee::display)).
    fn mark_display(&mut self, mut id: CheckedNodeId) {
        while let CheckedOp::Implicit { operand, .. } = &self.tables.expressions[id.0 as usize].op {
            id = *operand;
        }
        let call = &mut self.tables.expressions[id.0 as usize].op;
        if let Some(callee) = call.callee_slot() {
            callee.get_or_insert_default().display = true;
        }
    }

    /// What the consumer of a subscript makes of it (`made`), the constructions
    /// its accessor pair's setter makes of display indexes sealed.
    fn sealed_displays<'m>(&mut self, made: &'m ValueUse) -> Cow<'m, ValueUse> {
        let indexes = [
            made.subscript_store.as_deref().map(|pair| &pair.indexes),
            (made.subscript_write_back.as_deref()).map(|pair| &pair.indexes),
        ];
        if (indexes.into_iter().flatten()).all(|indexes| indexes.setter_displays.is_empty()) {
            return Cow::Borrowed(made);
        }
        let mut made = made.clone();
        let store = (made.subscript_store.as_deref_mut()).map(|pair| &mut pair.indexes);
        let written_back = (made.subscript_write_back.as_deref_mut()).map(|pair| &mut pair.indexes);
        for display in (store.into_iter().chain(written_back))
            .flat_map(|indexes| indexes.setter_displays.iter_mut())
        {
            let construction = self.expression(display.construction);
            self.mark_display(construction);
            display.construction = construction;
        }
        Cow::Owned(made)
    }

    /// Node `id` under implicit operations `ops`, one node per operation,
    /// innermost first: the outermost.
    fn implicit(&mut self, id: CheckedNodeId, ops: Vec<ImplicitOp>) -> CheckedNodeId {
        ops.into_iter().fold(id, |operand, op| {
            let wrapper = CheckedNodeId(self.tables.expressions.len() as u32);
            let node = implicit_node(
                self.ctx,
                wrapper,
                op,
                &self.tables.expressions[operand.0 as usize],
            );
            self.tables.expressions.push(node);
            wrapper
        })
    }

    /// The outermost lifted applications among `candidates`, the emitted
    /// nodes under an operand in walk order.
    fn outermost(&self, candidates: Option<&Vec<CheckedNodeId>>) -> Vec<CheckedNodeId> {
        let mut outermost = Outermost::default();
        candidates
            .into_iter()
            .flatten()
            .copied()
            .filter(|candidate| {
                self.emitted
                    .expressions
                    .get(candidate.0 as usize)
                    .is_some_and(|node| {
                        let facts = held(node.facts.as_deref());
                        outermost.admits(node.at.span, self.read_as(&node.at, facts).is_some())
                    })
            })
            .collect()
    }

    /// The outermost lifted applications under emitted op `op`'s operands,
    /// chosen in pre-order: a function type's among the candidates the
    /// emitter recorded for it.
    fn lifted_under(&self, op: &CheckedOp) -> Vec<CheckedNodeId> {
        let mut candidates = Vec::new();
        let mut pending: Vec<CheckedNodeId> = op.operands().into_iter().rev().collect();
        while let Some(id) = pending.pop() {
            let Some(node) = self.emitted.expressions.get(id.0 as usize) else {
                continue;
            };
            candidates.push(id);
            match &node.op {
                Some(CheckedOp::TypeValue { .. }) => {
                    candidates.extend(node.applications.iter().flatten());
                }
                Some(op) => pending.extend(op.operands().into_iter().rev()),
                None => {}
            }
        }
        self.outermost(Some(&candidates))
    }

    /// The sealed nodes of a body's statements, its desugars spliced.
    fn block(&mut self, body: &[CheckedStmtId]) -> Vec<CheckedStmtId> {
        self.spliced(body)
            .into_iter()
            .map(|statement| self.statement(statement))
            .collect()
    }

    /// `body`, its desugars spliced ([`spliced`]).
    fn spliced(&self, body: &[CheckedStmtId]) -> Vec<CheckedStmtId> {
        spliced(self.emitted, body)
    }

    /// The binder and statements of the desugar of the loop target at
    /// `target`.
    fn loop_desugar(&self, target: Option<&SourceSpan>) -> Option<(&'a str, &'a [CheckedStmtId])> {
        let emitted = self.emitted;
        let desugar = emitted.desugars.get(target?)?;
        Some((desugar.binder.as_deref()?, &desugar.statements))
    }

    fn member_body(&mut self, body: &[CheckedStmtId], sealed: bool) -> Vec<CheckedStmtId> {
        if sealed { self.block(body) } else { Vec::new() }
    }

    /// The target of the destructuring statement at `at`, whose facts are
    /// `facts`, with each declared leaf's binding: the statement holds its
    /// leaves' bindings in its target's pre-order, as an op holds its
    /// results' attributes. A leaf the statement holds no binding for, or
    /// a binding no leaf takes, seals as missing at `at`. A sequence
    /// target's leaves are its desugar's declarations.
    fn destructuring_target(
        &self,
        target: &CheckedTarget,
        facts: &NodeFacts,
        at: &SourceSpan,
    ) -> CheckedTarget {
        let mut leaves = facts.declared_leaves.iter().flatten();
        let target = self.target(target, &mut leaves, at);
        if leaves.next().is_some() {
            self.unsealed.borrow_mut().miss(Some(at));
        }
        target
    }

    fn target<'l>(
        &self,
        target: &CheckedTarget,
        leaves: &mut impl Iterator<Item = &'l DeclaredLeaf>,
        at: &SourceSpan,
    ) -> CheckedTarget {
        let kind = match &target.kind {
            CheckedTargetKind::Declare { name, mode, .. } => {
                let leaf = leaves.next();
                if leaf.is_none() {
                    self.unsealed.borrow_mut().miss(Some(at));
                }
                CheckedTargetKind::Declare {
                    name: name.clone(),
                    mode: *mode,
                    binding: leaf.and_then(|leaf| leaf.binding),
                    binding_ty: leaf.and_then(|leaf| leaf.binding_ty),
                }
            }
            CheckedTargetKind::Tuple(items) => CheckedTargetKind::Tuple(
                items
                    .iter()
                    .map(|item| self.target(item, leaves, at))
                    .collect(),
            ),
            kind @ (CheckedTargetKind::Sequence(_)
            | CheckedTargetKind::Discard
            | CheckedTargetKind::Place(_)) => kind.clone(),
        };
        CheckedTarget {
            kind,
            span: target.span,
            syntax_id: target.syntax_id,
        }
    }

    /// The name a bracket's written base spells, read from the base's
    /// emitted op: a spelled construction may stand in its sealed place.
    fn bracket_base(&self, op: &CheckedOp) -> Option<&'a str> {
        let object = match op {
            CheckedOp::Index { object, .. } => object,
            CheckedOp::MultiIndex { object, args, .. }
                if args.iter().all(|argument| {
                    matches!(
                        argument,
                        crate::checked::CheckedSubscriptArg::Index(_)
                            | crate::checked::CheckedSubscriptArg::Keyword { .. }
                    )
                }) =>
            {
                object
            }
            _ => return None,
        };
        let emitted = self.emitted;
        match emitted.expressions.get(object.0 as usize)?.op.as_ref()? {
            CheckedOp::Identifier(name, _) => Some(name),
            _ => None,
        }
    }

    /// One case's planned commands and path reads, as emitted slots.
    fn case_program(
        plan: Option<&MatchPlan>,
        index: usize,
    ) -> (Vec<CheckedCommand>, Vec<CheckedPathRead>) {
        (
            plan.and_then(|plan| plan.cases.get(index))
                .cloned()
                .unwrap_or_default(),
            plan.and_then(|plan| plan.reads.get(index))
                .cloned()
                .unwrap_or_default(),
        )
    }

    /// An expression op as its node holds it once sealed, its operands
    /// still emitted slots.
    fn shape_expression(&self, node: &EmittedExpr, op: &CheckedOp, facts: &NodeFacts) -> CheckedOp {
        let respelled = self.respelled(node, op, facts);
        let op = respelled.as_ref().unwrap_or(op);
        if let Some(decided) = &facts.operation {
            let member_object = |callee: CheckedNodeId| match self
                .emitted
                .expressions
                .get(callee.0 as usize)?
                .op
                .as_ref()?
            {
                CheckedOp::Member { object, .. } => Some(*object),
                _ => None,
            };
            let operands = if let DecidedOp::ParamConstant { .. } = decided.as_ref() {
                Some(self.lifted_under(op))
            } else {
                decided.operands(op, member_object)
            };
            let Some(operands) = operands else {
                self.unsealed.borrow_mut().miss(Some(&node.at));
                return op.clone();
            };
            return decided.install(operands, op.result());
        }
        match op {
            // `reflect[T].field_ref[idx](s)` is the field's reference into
            // its one argument's place.
            CheckedOp::Invoke { args, .. }
                if let Some(step) = &facts.reflected_field
                    && let [base] = args.as_slice() =>
            {
                CheckedOp::FieldRef {
                    base: *base,
                    step: step.clone(),
                }
            }
            CheckedOp::Call {
                name,
                param_args,
                args,
                kwargs,
                result,
                selected,
            } => CheckedOp::Call {
                name: name.clone(),
                param_args: self.parameters(node, param_args, facts),
                args: args.clone(),
                kwargs: kwargs.clone(),
                result: *result,
                selected: selected.clone(),
            },
            CheckedOp::Invoke {
                callee,
                param_args,
                args,
                kwargs,
                result,
                selected,
            } => CheckedOp::Invoke {
                callee: *callee,
                param_args: self.parameters(node, param_args, facts),
                args: args.clone(),
                kwargs: kwargs.clone(),
                result: *result,
                selected: selected.clone(),
            },
            CheckedOp::Index {
                object,
                index,
                result,
                selected,
                ..
            } if takes_parameter_index(facts) => CheckedOp::Index {
                object: *object,
                index: match self.parameter_argument(
                    index,
                    subscript_argument(facts),
                    node.applications.first(),
                ) {
                    CheckedParamArg::Value(_) => CheckedParamArg::Attribute {
                        value: None,
                        applications: self.outermost(node.applications.first()),
                    },
                    argument => argument,
                },
                result: *result,
                selected: selected.clone(),
                lvalue: None,
            },
            // A `^` the check bound to a read parameter or receiver lends
            // its place and does not move it.
            CheckedOp::Transfer { value, .. } => CheckedOp::Transfer {
                value: *value,
                verdict: (!self.emitted.value_use(&node.at).borrowed_read_call_place).then(|| {
                    // A trivial value is copied, whatever takes the copy.
                    match facts.transfer_verdict {
                        Some(TransferVerdict::TrivialCopy) => TransferVerdict::TrivialCopy,
                        _ if self.emitted.value_use(&node.at).destroyed => TransferVerdict::Destroy,
                        verdict => verdict.unwrap_or(TransferVerdict::PlaceMove),
                    }
                }),
            },
            CheckedOp::IfExpr {
                cond,
                then_branch,
                else_branch,
                result,
                ..
            } => CheckedOp::IfExpr {
                cond: *cond,
                then_branch: *then_branch,
                else_branch: *else_branch,
                result: *result,
                comptime: facts
                    .comptime_conditional
                    .then(|| self.comptime_condition(*cond))
                    .flatten(),
            },
            CheckedOp::Compare { first, rest, .. } => CheckedOp::Compare {
                first: *first,
                rest: rest.clone(),
                links: facts.compare_links.clone().unwrap_or_default(),
            },
            CheckedOp::TypeValue { .. } => CheckedOp::TypeValue {
                ty: facts.type_operand,
                applications: self.outermost(node.applications.first()),
            },
            CheckedOp::Comprehension {
                kind,
                key,
                value,
                clauses,
                result,
                selected,
            } => {
                let mut protocols = facts.iteration_protocols.iter().flatten();
                CheckedOp::Comprehension {
                    result: *result,
                    selected: selected.clone(),
                    kind: *kind,
                    key: *key,
                    value: *value,
                    clauses: clauses
                        .iter()
                        .enumerate()
                        .map(|(index, clause)| {
                            let target = node.loop_targets.get(index).and_then(Option::as_ref);
                            self.clause(clause, target, &mut protocols)
                        })
                        .collect(),
                }
            }
            op => op.clone(),
        }
    }

    /// A call's written bracket arguments, one per parameter as emitted,
    /// regrouped as its binder laid them out, each one the check bound to
    /// an attribute that attribute.
    fn parameters(
        &self,
        node: &EmittedExpr,
        written: &[CheckedParameter],
        facts: &NodeFacts,
    ) -> Vec<CheckedParameter> {
        let written: Vec<&CheckedParamArg> = written
            .iter()
            .filter_map(|parameter| parameter.arguments.first())
            .collect();
        parameter_layout(facts.parameter_attributes.as_ref(), written.len())
            .into_iter()
            .map(|(declaration, bound)| CheckedParameter {
                declaration,
                arguments: bound
                    .into_iter()
                    .map(|(position, attribute)| {
                        self.parameter_argument(
                            written[position],
                            attribute,
                            node.applications.get(position),
                        )
                    })
                    .collect(),
            })
            .collect()
    }

    /// The written bracket argument `argument` as bound to `attribute`:
    /// a value bound to one is the attribute, holding the lambda it is or
    /// the outermost lifted applications among `candidates`.
    fn parameter_argument(
        &self,
        argument: &CheckedParamArg,
        attribute: Option<PayloadTyArg>,
        candidates: Option<&Vec<CheckedNodeId>>,
    ) -> CheckedParamArg {
        match argument {
            CheckedParamArg::Value(value) if attribute.is_some() => {
                let lambda = self
                    .emitted
                    .expressions
                    .get(value.0 as usize)
                    .is_some_and(|node| matches!(node.op, Some(CheckedOp::Lambda { .. })));
                CheckedParamArg::Attribute {
                    value: attribute,
                    applications: if lambda {
                        vec![*value]
                    } else {
                        self.outermost(candidates)
                    },
                }
            }
            CheckedParamArg::Named { name, value } => CheckedParamArg::Named {
                name: name.clone(),
                value: Box::new(self.parameter_argument(value, attribute, candidates)),
            },
            argument => argument.clone(),
        }
    }

    /// A comprehension clause, a `for` with the next of `protocols`, those
    /// the check resolved for the comprehension's `for` clauses. One whose written
    /// target `target` the check desugared binds the desugar's binder, and holds the desugar's
    /// statements, spliced as a body's are.
    fn clause(
        &self,
        clause: &CheckedComprehensionClause,
        target: Option<&SourceSpan>,
        protocols: &mut impl Iterator<Item = &'a IterationProtocol>,
    ) -> CheckedComprehensionClause {
        let CheckedComprehensionClause::For {
            var, binding, iter, ..
        } = clause
        else {
            return clause.clone();
        };
        let protocol = protocols.next().cloned().map(Box::new);
        match self.loop_desugar(target) {
            Some((binder, statements)) => CheckedComprehensionClause::For {
                var: binder.to_string(),
                binding: BindingMode::Immutable,
                iter: *iter,
                target: self.spliced(statements),
                protocol,
            },
            None => CheckedComprehensionClause::For {
                var: var.clone(),
                binding: *binding,
                iter: *iter,
                target: Vec::new(),
                protocol,
            },
        }
    }

    /// A statement op other than a struct or a trait as its node holds it once
    /// sealed, its operands still emitted slots and its bodies spliced.
    fn shape_statement(
        &self,
        node: &EmittedStmt,
        op: &CheckedStmtOp,
        facts: &NodeFacts,
    ) -> CheckedStmtOp {
        let optional =
            |body: &Option<Vec<CheckedStmtId>>| body.as_ref().map(|body| self.spliced(body));
        match op {
            CheckedStmtOp::Def(def) => {
                CheckedStmtOp::Def(Box::new(self.shape_def(&node.at, def, facts)))
            }
            CheckedStmtOp::VarDecl { name, value, .. } => CheckedStmtOp::VarDecl {
                name: name.clone(),
                applications: self.outermost(Some(&node.applications)),
                value: *value,
            },
            CheckedStmtOp::Destructure { target, value, .. } => CheckedStmtOp::Destructure {
                target: self.destructuring_target(target, facts, &node.at),
                value: *value,
                elements: facts.tuple_unpack_plan.clone().unwrap_or_default(),
            },
            CheckedStmtOp::Assign { name, value, .. } => CheckedStmtOp::Assign {
                name: name.clone(),
                value: *value,
                invalidations: facts.interior_invalidations.clone().unwrap_or_default(),
            },
            CheckedStmtOp::AugAssign {
                place, op, value, ..
            } => CheckedStmtOp::AugAssign {
                place: *place,
                op: *op,
                value: *value,
                inplace: facts.augmented_in_place.clone(),
            },
            CheckedStmtOp::Comptime {
                name,
                where_clauses,
                value,
                ..
            } => CheckedStmtOp::Comptime {
                name: name.clone(),
                where_clauses: where_clauses.clone(),
                value: *value,
                denotes: facts.comptime_value.as_deref().copied(),
                display: facts.comptime_display.as_deref().copied(),
            },
            CheckedStmtOp::ComptimeAssert { cond, message, .. } => CheckedStmtOp::ComptimeAssert {
                cond: *cond,
                message: *message,
                value: self.comptime_condition(*cond),
                denotes: facts.comptime_value.as_deref().copied(),
                fails: facts.failing_assertion,
            },
            CheckedStmtOp::If { branches, orelse } => CheckedStmtOp::If {
                branches: self.branches(branches, facts),
                orelse: optional(orelse),
            },
            CheckedStmtOp::ComptimeIf {
                branches, orelse, ..
            } => CheckedStmtOp::ComptimeIf {
                branches: self.branches(branches, facts),
                values: branches
                    .iter()
                    .map(|(condition, _)| {
                        condition
                            .boolean()
                            .and_then(|cond| self.comptime_condition(cond))
                    })
                    .collect(),
                orelse: optional(orelse),
            },
            CheckedStmtOp::While { cond, body, orelse } => CheckedStmtOp::While {
                cond: Self::condition(cond, facts),
                body: self.spliced(body),
                orelse: optional(orelse),
            },
            CheckedStmtOp::Guard { cond, orelse } => CheckedStmtOp::Guard {
                cond: Self::condition(cond, facts),
                orelse: self.spliced(orelse),
            },
            CheckedStmtOp::ComptimeFor {
                var, iter, body, ..
            } => CheckedStmtOp::ComptimeFor {
                var: var.clone(),
                iter: *iter,
                body: self.spliced(body),
                iteration: self.expression_facts(*iter).comptime_iteration.clone(),
            },
            CheckedStmtOp::Match { cases, .. } => {
                let plan = facts.match_plan.as_ref();
                CheckedStmtOp::Match {
                    anchor: Self::anchor(plan),
                    cases: self.cases(cases, plan),
                    emission: plan.map_or_default(|plan| plan.emission.clone()),
                }
            }
            CheckedStmtOp::ComptimeMatch { cases, .. } => {
                let plan = facts.match_plan.as_ref();
                CheckedStmtOp::ComptimeMatch {
                    anchor: Self::anchor(plan),
                    cases: self.cases(cases, plan),
                }
            }
            CheckedStmtOp::For {
                var,
                binding,
                iter,
                body,
                orelse,
                ..
            } => {
                let protocol = (facts.iteration_protocols.iter().flatten().next())
                    .cloned()
                    .map(Box::new);
                match self.loop_desugar(node.loop_target.as_ref()) {
                    Some((binder, statements)) => CheckedStmtOp::For {
                        var: binder.to_string(),
                        binding: BindingMode::Immutable,
                        iter: *iter,
                        body: self.spliced(&[statements, body].concat()),
                        orelse: optional(orelse),
                        protocol,
                    },
                    None => CheckedStmtOp::For {
                        var: var.clone(),
                        binding: *binding,
                        iter: *iter,
                        body: self.spliced(body),
                        orelse: optional(orelse),
                        protocol,
                    },
                }
            }
            CheckedStmtOp::With { items, body } => CheckedStmtOp::With {
                items: items.clone(),
                body: self.spliced(body),
            },
            CheckedStmtOp::Try {
                body,
                handlers,
                orelse,
                finalbody,
                ..
            } => {
                let handling = facts.try_handling.as_ref();
                CheckedStmtOp::Try {
                    body: self.spliced(body),
                    handlers: handlers
                        .iter()
                        .enumerate()
                        .map(|(index, handler)| {
                            let decided =
                                handling.and_then(|handling| handling.handlers.get(index));
                            CheckedExcept {
                                name: decided.map_or_else(
                                    || handler.name.clone(),
                                    |decided| decided.name.clone(),
                                ),
                                binding: decided.and_then(|decided| decided.binding),
                                error_ty: decided.map(|decided| decided.error_ty),
                                raises: decided.map_or_default(|decided| decided.raises.clone()),
                                body: self.spliced(&handler.body),
                            }
                        })
                        .collect(),
                    orelse: optional(orelse),
                    finalbody: optional(finalbody),
                    forwards: handling.map_or_default(|handling| handling.forwards.clone()),
                }
            }
            CheckedStmtOp::Raise { value, .. } => CheckedStmtOp::Raise {
                value: *value,
                raised: facts.raised_error,
            },
            CheckedStmtOp::Scope(body) => CheckedStmtOp::Scope(self.spliced(body)),
            op => op.clone(),
        }
    }

    /// The `Bool` parameter value the check recorded for the compile-time
    /// test whose condition is the emitted node `slot`: the `i1` attribute
    /// of the op testing it.
    fn comptime_condition(&self, slot: CheckedNodeId) -> Option<TableParam> {
        let node = self.emitted.expressions.get(slot.0 as usize)?;
        self.emitted.value_use(&node.at).comptime_condition
    }

    fn expression_facts(&self, slot: CheckedNodeId) -> &'a NodeFacts {
        let emitted = self.emitted;
        emitted
            .expressions
            .get(slot.0 as usize)
            .map_or(&NodeFacts::EMPTY, |node| held(node.facts.as_deref()))
    }

    fn anchor(plan: Option<&MatchPlan>) -> Option<CheckedStmtId> {
        plan.and_then(|plan| plan.anchor)
    }

    fn branches(
        &self,
        branches: &[(CheckedCondition, Vec<CheckedStmtId>)],
        facts: &NodeFacts,
    ) -> Vec<(CheckedCondition, Vec<CheckedStmtId>)> {
        branches
            .iter()
            .map(|(condition, body)| (Self::condition(condition, facts), self.spliced(body)))
            .collect()
    }

    /// A `case` condition with the plan the check recorded for its value in
    /// `facts`, its statement's, whose anchor then holds the value.
    fn condition(condition: &CheckedCondition, facts: &NodeFacts) -> CheckedCondition {
        match condition {
            CheckedCondition::Case {
                subject: subject @ CaseSubject::Value(value),
                ..
            } => {
                let plan = (facts.case_plans.iter().flatten()).find(|plan| plan.value == *value);
                CheckedCondition::Case {
                    subject: plan.map_or(*subject, |plan| CaseSubject::Anchor(plan.anchor)),
                    commands: plan.map_or_default(|plan| plan.commands.clone()),
                    reads: plan.map_or_default(|plan| plan.reads.clone()),
                }
            }
            condition => condition.clone(),
        }
    }

    /// A match's cases with its `plan`: a `comptime match` case's guard is
    /// a conjunct of its condition, which holds its own copy of it.
    fn cases(&self, cases: &[CheckedMatchCase], plan: Option<&MatchPlan>) -> Vec<CheckedMatchCase> {
        let comptime = plan.is_some_and(|plan| !plan.conditions.is_empty());
        cases
            .iter()
            .enumerate()
            .map(|(index, case)| {
                let (commands, reads) = Self::case_program(plan, index);
                let condition = plan
                    .and_then(|plan| plan.conditions.get(index).copied())
                    .flatten();
                CheckedMatchCase {
                    commands,
                    reads,
                    guard: case.guard.filter(|_| !comptime),
                    condition,
                    condition_value: condition.and_then(|cond| self.comptime_condition(cond)),
                    body: self.spliced(&case.body),
                    unreachable: plan
                        .and_then(|plan| plan.unreachable.get(index).copied())
                        .unwrap_or(false),
                }
            })
            .collect()
    }

    /// A `def` declared at `at` as its node holds it: its symbol and signature
    /// from its sites, its captures and storage from its `facts`.
    fn shape_def(&self, at: &SourceSpan, def: &CheckedDef, facts: &NodeFacts) -> CheckedDef {
        let syntax = at.syntax.unwrap_or(SyntaxId(0));
        let symbol =
            self.signatures
                .function_symbol(at.source.as_ref(), at.span, syntax, &def.name);
        let signature =
            self.signatures
                .function(at.source.as_ref(), at.span, syntax, def.params.len());
        CheckedDef {
            symbol,
            signature,
            body: self.spliced(&def.body),
            captures: facts.captures.clone().unwrap_or_default(),
            storage: facts.closure_storage.as_deref().cloned(),
            ..def.clone()
        }
    }

    fn expressions(&mut self, values: &[CheckedNodeId]) -> Vec<CheckedNodeId> {
        values.iter().map(|value| self.expression(*value)).collect()
    }

    /// A struct declared at `at`: its methods' symbols and signatures and
    /// its fields' types and conventions from its sites.
    fn structure(
        &mut self,
        at: &SourceSpan,
        declaration: &CheckedStruct,
        bodies: bool,
    ) -> CheckedStruct {
        let name = &declaration.name;
        let conformance_conditions = declaration
            .conformance_conditions
            .iter()
            .map(|(entry, value)| (entry.clone(), self.expression(*value)))
            .collect();
        let where_clauses = self.expressions(&declaration.where_clauses);
        let associated = declaration
            .associated
            .iter()
            .map(|member| CheckedStructComptime {
                name: member.name.clone(),
                where_clauses: self.expressions(&member.where_clauses),
                value: self.expression(member.value),
            })
            .collect();
        let mut methods = Vec::with_capacity(declaration.methods.len());
        for (position, method) in declaration.methods.iter().enumerate() {
            let symbol = self.signatures.method_symbol(
                at.source.as_ref(),
                name,
                position,
                &method.registered,
            );
            let signature =
                self.signatures
                    .method(at.source.as_ref(), name, position, method.params.len());
            let params = map_params(self, &method.params);
            let where_clauses = self.expressions(&method.where_clauses);
            let body = self.member_body(&method.body, bodies);
            methods.push(CheckedMethod {
                symbol,
                signature,
                params,
                where_clauses,
                body,
                ..method.clone()
            });
        }
        let fields = self.signatures.fields(
            at.source.as_ref(),
            name,
            declaration.fields.iter().map(|field| field.name.clone()),
        );
        CheckedStruct {
            conformance_conditions,
            where_clauses,
            fields,
            associated,
            methods,
            ..declaration.clone()
        }
    }

    /// A trait declared at `at`: its methods' symbols and signatures from
    /// its sites.
    fn trait_declaration(
        &mut self,
        at: &SourceSpan,
        declaration: &CheckedTrait,
        bodies: bool,
    ) -> CheckedTrait {
        let name = &declaration.name;
        let mut methods = Vec::with_capacity(declaration.methods.len());
        for (index, method) in declaration.methods.iter().enumerate() {
            let symbol =
                self.signatures
                    .method_symbol(at.source.as_ref(), name, index, &method.name);
            let signature =
                self.signatures
                    .method(at.source.as_ref(), name, index, method.params.len());
            let params = map_params(self, &method.params);
            let where_clauses = self.expressions(&method.where_clauses);
            let default = method.default.as_ref().map(|default| CheckedTraitDefault {
                body: self.member_body(&default.body, bodies),
                inline: default.inline,
            });
            methods.push(CheckedTraitMethod {
                symbol,
                signature,
                params,
                where_clauses,
                default,
                ..method.clone()
            });
        }
        let comptime_members = declaration
            .comptime_members
            .iter()
            .map(|member| CheckedTraitComptime {
                name: member.name.clone(),
                where_clauses: self.expressions(&member.where_clauses),
            })
            .collect();
        CheckedTrait {
            methods,
            comptime_members,
            ..declaration.clone()
        }
    }

    /// A placeholder for an expression no emitted node or op holds, at
    /// `at` where the seal knows it: the walk stays total, and the tables
    /// are rejected.
    fn missing_expression(&mut self, at: Option<&SourceSpan>) -> CheckedNodeId {
        self.unsealed.get_mut().miss(at);
        let id = CheckedNodeId(self.tables.expressions.len() as u32);
        self.tables.expressions.push(expression_node(
            self.ctx,
            id,
            CheckedOp::None,
            (Span::default(), None, SyntaxId(0)),
            (&NodeFacts::EMPTY, &super::ValueUse::EMPTY),
            None,
        ));
        id
    }

    /// As [`Self::missing_expression`], for a statement.
    fn missing_statement(&mut self, at: Option<&SourceSpan>) -> CheckedStmtId {
        self.unsealed.get_mut().miss(at);
        let id = CheckedStmtId(self.tables.statements.len() as u32);
        self.tables.statements.push(statement_node(
            id,
            CheckedStmtOp::Pass,
            (Span::default(), None, SyntaxId(0)),
            &NodeFacts::EMPTY,
        ));
        id
    }
}

/// `body` with each `with` statement and sequence destructuring the check
/// desugared replaced by its desugar's statements, spliced in turn.
fn spliced(emitted: &EmittedNodes, body: &[CheckedStmtId]) -> Vec<CheckedStmtId> {
    (body.iter())
        .flat_map(|statement| match statement_desugar(emitted, *statement) {
            Some(desugar) => spliced(emitted, &desugar.statements),
            None => vec![*statement],
        })
        .collect()
}

/// The desugar that replaces `statement`, a `with` statement or a
/// destructuring.
fn statement_desugar(emitted: &EmittedNodes, statement: CheckedStmtId) -> Option<&EmittedDesugar> {
    let node = emitted.statements.get(statement.0 as usize)?;
    if !matches!(
        node.op,
        Some(CheckedStmtOp::With { .. } | CheckedStmtOp::Destructure { .. })
    ) {
        return None;
    }
    emitted
        .desugars
        .get(&node.at)
        .filter(|desugar| desugar.binder.is_none())
}

/// Whether `value` applies a module constant's lifted function
/// (`$comptime$NAME$module`), which names the constant at every read.
fn names_module_constant(ctx: &Context, value: TableParam) -> bool {
    (value.key().application(ctx)).is_some_and(|(function, _)| {
        matches!(lifted_owner(function), Some(LiftedOwner::Constant(_)))
    })
}

/// Whether `op` is a display or an initializer list, which its consumer makes
/// the construction of its type.
const fn is_display(op: &CheckedOp) -> bool {
    matches!(
        op,
        CheckedOp::ListLit(..) | CheckedOp::BraceLit(..) | CheckedOp::InitializerList { .. }
    )
}

/// A node's facts, or none recorded.
fn held(facts: Option<&NodeFacts>) -> &NodeFacts {
    facts.unwrap_or(&NodeFacts::EMPTY)
}

#[cfg(test)]
mod tests {
    use super::{SealSource, Sealing, spliced};
    use crate::ast_type::AstType;
    use crate::checked::{
        BracketBinding, BracketBound, CheckedCallBoundary, CheckedCallContract, CheckedCapture,
        CheckedCommand, CheckedCondition, CheckedDef, CheckedDefaultWrapper, CheckedExcept,
        CheckedFnParam, CheckedMatchCase, CheckedMethod, CheckedNodeId, CheckedOp,
        CheckedPairIndexes, CheckedParamArg, CheckedParameter, CheckedPathRead, CheckedSignature,
        CheckedStmtId, CheckedStmtOp, CheckedStruct, CheckedSubscriptStore,
        CheckedSubscriptWriteBack, CheckedTables, CheckedWithItem, ConformanceFacts, DecidedOp,
        DeclarationSites, ImplicitConstruct, ImplicitOp, InteriorInvalidation, MatchEmission,
        MatchPlan, NodeFacts, Signatures, TransferVerdict,
    };
    use crate::emitted::Unsealed;
    use crate::emitted::{
        EmittedDesugar, EmittedExpr, EmittedNodes, EmittedSlot, EmittedStmt, ValueUse,
    };
    use crate::steps::StmtPart;
    use crate::unit::LoweringUnit;
    use mojito_ast::ast::{
        CaptureKind, Expr, ExprKind, MethodProvenance, ParamArg, ParamKind, Stmt, StmtKind,
    };
    use mojito_common::owner::OwnerId;
    use mojito_common::token::{SourceSpan, SyntaxId};
    use mojito_dialect::declaration::{InlineLevel, ResultConvention};
    use mojito_dialect::kgen::param::ParamKey;
    use mojito_dialect::lit::origin::owner_origin;
    use mojito_dialect::lit::types::OriginMutSlot;
    use mojito_dialect::named_types::int_literal;
    use mojito_dialect::types::PayloadTyArg;
    use pliron::context::Context;
    use std::collections::{HashMap, HashSet};
    use std::sync::Arc;

    /// Syntax whose every node has an occurrence of its own.
    #[derive(Default)]
    struct Syntax(usize);

    impl Syntax {
        fn expr(&mut self, kind: ExprKind) -> Expr {
            self.0 += 1;
            let mut expression = Expr::new(kind, (self.0, self.0 + 1));
            expression.syntax_id = SyntaxId(self.0 as u64);
            expression
        }

        fn stmt(&mut self, kind: StmtKind) -> Stmt {
            self.0 += 1;
            let mut statement = Stmt::new(kind, (self.0, self.0 + 1));
            statement.syntax_id = SyntaxId(self.0 as u64);
            statement
        }
    }

    /// Emitted nodes allocated one at a time, each indexed by its syntax.
    #[derive(Default)]
    struct Emitted(EmittedNodes);

    impl Emitted {
        fn expr(
            &mut self,
            syntax: &Expr,
            op: CheckedOp,
            applications: Vec<Vec<crate::checked::CheckedNodeId>>,
        ) -> crate::checked::CheckedNodeId {
            let id = crate::checked::CheckedNodeId(self.0.expressions.len() as u32);
            self.0.expressions.push(EmittedExpr {
                at: syntax.source_span(),
                op: Some(op),
                applications,
                loop_targets: Vec::new(),
                facts: None,
            });
            self.0
                .index
                .insert(syntax.source_span(), EmittedSlot::Expression(id));
            id
        }

        fn stmt(&mut self, syntax: &Stmt, op: CheckedStmtOp) -> crate::checked::CheckedStmtId {
            let id = crate::checked::CheckedStmtId(self.0.statements.len() as u32);
            self.0.statements.push(EmittedStmt {
                at: syntax.source_span(),
                op: Some(op),
                applications: Vec::new(),
                loop_target: None,
                facts: None,
            });
            self.0
                .index
                .insert(syntax.source_span(), EmittedSlot::Statement(id));
            id
        }

        /// What the consumer of `syntax` makes of its value.
        fn used(&mut self, syntax: &Expr, made: ValueUse) {
            self.0.uses.insert(syntax.source_span(), made);
        }
    }

    /// What `seal` leaves of `emitted`, over no declaration site.
    fn sealing(
        ctx: &Context,
        emitted: &EmittedNodes,
        seal: impl FnOnce(&mut Sealing, SealSource<'_>),
    ) -> Result<Arc<CheckedTables>, Unsealed> {
        let (sites, conformances) = (DeclarationSites::default(), ConformanceFacts::default());
        let source = SealSource {
            ctx,
            emitted,
            signatures: Signatures {
                checked_types: &sites.checked_types,
                generic_parameters: &sites.generic_parameters,
                declaration_effects: &sites.declaration_effects,
                fieldwise_conventions: &conformances.fieldwise_conventions,
                declaration_symbols: &sites.declaration_symbols,
            },
        };
        let mut sealing = Sealing::default();
        seal(&mut sealing, source);
        sealing.finish()
    }

    /// Seal the statement emitted at `slot` as the check does, a compound one a
    /// part at a time.
    fn stepped(
        sealing: &mut Sealing,
        source: SealSource<'_>,
        slot: CheckedStmtId,
    ) -> CheckedStmtId {
        let Some(mut open) = sealing.open(source, slot) else {
            return sealing.statement(source, slot);
        };
        for part in open.node().op.parts() {
            match part {
                StmtPart::Expression(slot) => {
                    sealing.expression(source, &mut open, slot);
                }
                StmtPart::Statement { id, .. } => {
                    let sealed = stepped(sealing, source, id);
                    open.hold(id, sealed);
                }
            }
        }
        sealing.close(open)
    }

    /// Seal the statement emitted at `slot` as root `position`.
    fn seal_root(
        sealing: &mut Sealing,
        source: SealSource<'_>,
        position: usize,
        slot: CheckedStmtId,
    ) {
        let slots = spliced(source.emitted, &[slot]);
        let ids = (slots.into_iter())
            .map(|slot| stepped(sealing, source, slot))
            .collect();
        sealing.place_root(position, ids);
    }

    /// Seal the statements emitted at `slots` as the body `unit` names.
    fn seal_body(
        sealing: &mut Sealing,
        source: SealSource<'_>,
        unit: LoweringUnit<'_>,
        slots: Vec<CheckedStmtId>,
    ) {
        let ids = (slots.into_iter())
            .map(|slot| stepped(sealing, source, slot))
            .collect();
        sealing.place_body(unit, ids);
    }

    /// The function `f` of `body`.
    fn def_of(body: Vec<CheckedStmtId>) -> CheckedStmtOp {
        CheckedStmtOp::Def(Box::new(declared(body)))
    }

    /// The declaration of the function `f` of `body`.
    fn declared(body: Vec<CheckedStmtId>) -> CheckedDef {
        CheckedDef {
            name: "f".to_string(),
            symbol: String::new(),
            signature: CheckedSignature::default(),
            params: Vec::new(),
            positional_only: None,
            keyword_only: None,
            raises: false,
            where_clauses: Vec::new(),
            body,
            captures: Vec::new(),
            capture_list: false,
            storage: None,
            inline: InlineLevel::Automatic,
            unavailable: false,
        }
    }

    /// The tables sealed from `emitted` with the roots the nodes of
    /// `statements`, each of `facts` on the node its occurrence's index
    /// names.
    fn sealed(
        ctx: &Context,
        emitted: &EmittedNodes,
        statements: &[Stmt],
        facts: &HashMap<SourceSpan, NodeFacts>,
    ) -> Result<Arc<CheckedTables>, Unsealed> {
        let mut emitted = emitted.clone();
        for (at, record) in facts {
            let slot = emitted.index.get(at).expect("a test fact names a node");
            let held = match *slot {
                EmittedSlot::Expression(id) => &mut emitted.expressions[id.0 as usize].facts,
                EmittedSlot::Statement(id) => &mut emitted.statements[id.0 as usize].facts,
            };
            *held = Some(Box::new(record.clone()));
        }
        sealing(ctx, &emitted, |sealing, source| {
            for (position, statement) in statements.iter().enumerate() {
                let slot = match emitted.index.get(&statement.source_span()) {
                    Some(EmittedSlot::Statement(id)) => *id,
                    _ => EmittedNodes::MISSING,
                };
                seal_root(sealing, source, position, slot);
            }
        })
    }

    /// The end of the interiors below `owner`'s place.
    fn interior_invalidation(ctx: &Context, owner: u32) -> InteriorInvalidation {
        InteriorInvalidation {
            base: owner_origin(ctx, OwnerId(owner), OriginMutSlot::Known(true)),
            except: None,
            include_base_generation: false,
        }
    }

    /// A selected accessor whose call ends `invalidations`.
    fn contract_ending(
        ctx: &Context,
        invalidations: Vec<InteriorInvalidation>,
    ) -> CheckedCallContract {
        CheckedCallContract {
            target: "accessor".to_string(),
            raises: None,
            result_ty: AstType::int(ctx),
            result_adapter: None,
            receiver_requires_place: true,
            receiver_elided: false,
            receiver_convention: None,
            arguments: Vec::new(),
            captures: Vec::new(),
            reference_result: None,
            parameter_arguments: Vec::new(),
            param_decls: None,
            instantiated_args: Vec::new(),
            boundary: CheckedCallBoundary {
                arguments: Vec::new(),
                invalidations,
            },
            refined_bound: None,
            raise_conversion: None,
        }
    }

    fn written(slot: crate::checked::CheckedNodeId) -> CheckedParameter {
        CheckedParameter {
            declaration: None,
            arguments: vec![CheckedParamArg::Value(slot)],
        }
    }

    #[test]
    fn a_call_seals_its_bracket_arguments_in_declaration_order() {
        let ctx = &Context::new();
        let mut syntax = Syntax::default();
        let (a, b, y) = (
            syntax.expr(ExprKind::Identifier("a".to_string())),
            syntax.expr(ExprKind::Identifier("b".to_string())),
            syntax.expr(ExprKind::Identifier("y".to_string())),
        );
        let call = syntax.expr(ExprKind::Call {
            name: "f".to_string(),
            param_args: vec![ParamArg::Value(a.clone()), ParamArg::Value(b.clone())],
            args: vec![y.clone()],
            kwargs: Vec::new(),
        });
        let statement = syntax.stmt(StmtKind::Expr(call.clone()));
        let mut emitted = Emitted::default();
        let (a_slot, b_slot, y_slot) = (
            emitted.expr(&a, CheckedOp::Identifier("a".to_string(), None), Vec::new()),
            emitted.expr(&b, CheckedOp::Identifier("b".to_string(), None), Vec::new()),
            emitted.expr(&y, CheckedOp::Identifier("y".to_string(), None), Vec::new()),
        );
        let call_slot = emitted.expr(
            &call,
            CheckedOp::Call {
                name: "f".to_string(),
                param_args: vec![written(a_slot), written(b_slot)],
                args: vec![y_slot],
                kwargs: Vec::new(),
                result: ResultConvention::Direct,
                selected: None,
            },
            vec![vec![a_slot], vec![b_slot]],
        );
        emitted.stmt(&statement, CheckedStmtOp::Expr(call_slot));
        let facts = HashMap::from([(
            call.source_span(),
            NodeFacts {
                parameter_attributes: Some(BracketBinding {
                    slots: vec![
                        vec![BracketBound {
                            position: 1,
                            attribute: Some(PayloadTyArg::Ty(AstType::int(ctx).0)),
                        }],
                        vec![BracketBound {
                            position: 0,
                            attribute: None,
                        }],
                    ],
                    declarations: vec![Some("T".to_string()), Some("n".to_string())],
                }),
                ..NodeFacts::default()
            },
        )]);
        let sealed = sealed(ctx, &emitted.0, &[statement], &facts).expect("every node was emitted");
        assert_eq!(
            sealed.expressions.len(),
            3,
            "the attribute's value has no node"
        );
        assert_eq!(sealed.statements.len(), 1);
        assert_eq!(sealed.roots(), &[crate::checked::CheckedStmtId(0)]);
        let Some(CheckedOp::Call {
            param_args, args, ..
        }) = sealed.expressions.last().map(|node| &node.op)
        else {
            unreachable!("the root expression is the call")
        };
        assert_eq!(
            args,
            &[crate::checked::CheckedNodeId(1)],
            "the value argument is sealed after the bracket value it follows"
        );
        let declarations: Vec<_> = param_args
            .iter()
            .map(|parameter| parameter.declaration.as_deref())
            .collect();
        assert_eq!(declarations, [Some("T"), Some("n")]);
        assert!(matches!(
            param_args[0].arguments.as_slice(),
            [CheckedParamArg::Attribute { value: Some(_), applications }] if applications.is_empty()
        ));
        assert!(matches!(
            param_args[1].arguments.as_slice(),
            [CheckedParamArg::Value(crate::checked::CheckedNodeId(0))]
        ));
        assert!(matches!(
            &sealed.expressions[0].op,
            CheckedOp::Identifier(name, _) if name == "a"
        ));
    }

    #[test]
    fn a_with_statement_splices_its_desugar_and_a_nested_one() {
        let ctx = &Context::new();
        let mut syntax = Syntax::default();
        let (first, second, third) = (
            syntax.stmt(StmtKind::Pass),
            syntax.stmt(StmtKind::Pass),
            syntax.stmt(StmtKind::Pass),
        );
        let with = |syntax: &mut Syntax| {
            syntax.stmt(StmtKind::With {
                items: Vec::new(),
                body: Vec::new(),
            })
        };
        let (inner, outer) = (with(&mut syntax), with(&mut syntax));
        let scope = syntax.stmt(StmtKind::Scope(vec![outer.clone()]));
        let mut emitted = Emitted::default();
        let slots: Vec<_> = [&first, &second, &third]
            .into_iter()
            .map(|statement| emitted.stmt(statement, CheckedStmtOp::Pass))
            .collect();
        let empty_with = || CheckedStmtOp::With {
            items: Vec::new(),
            body: Vec::new(),
        };
        let inner_slot = emitted.stmt(&inner, empty_with());
        let outer_slot = emitted.stmt(&outer, empty_with());
        emitted.stmt(&scope, CheckedStmtOp::Scope(vec![outer_slot]));
        emitted.0.desugars.insert(
            outer.source_span(),
            EmittedDesugar {
                statements: vec![slots[0], inner_slot],
                binder: None,
            },
        );
        emitted.0.desugars.insert(
            inner.source_span(),
            EmittedDesugar {
                statements: vec![slots[1], slots[2]],
                binder: None,
            },
        );
        let sealed =
            sealed(ctx, &emitted.0, &[scope], &HashMap::new()).expect("every node was emitted");
        assert_eq!(
            sealed.statements.len(),
            4,
            "the `with` statements are replaced"
        );
        let Some(CheckedStmtOp::Scope(body)) =
            (sealed.statement(sealed.roots()[0])).map(|statement| &statement.op)
        else {
            unreachable!("the root statement is the scope")
        };
        assert_eq!(body.len(), 3);
        for (statement, written) in body.iter().zip([1, 2, 3]) {
            let node = sealed.statement(*statement).expect("a sealed statement");
            assert!(matches!(node.op, CheckedStmtOp::Pass));
            assert_eq!(node.span, (written, written + 1));
        }
    }

    #[test]
    fn a_spelled_sugar_seals_as_its_construction_with_the_sugars_conversion() {
        let ctx = &Context::new();
        let mut syntax = Syntax::default();
        let construction = syntax.expr(ExprKind::Identifier("x".to_string()));
        let sugar = syntax.expr(ExprKind::Int(5u64.into()));
        let statement = syntax.stmt(StmtKind::Expr(sugar.clone()));
        let mut emitted = Emitted::default();
        let sugar_slot = emitted.expr(&sugar, CheckedOp::Int(5u64.into()), Vec::new());
        let construction_slot = emitted.expr(
            &construction,
            CheckedOp::Identifier("x".to_string(), None),
            Vec::new(),
        );
        emitted.stmt(&statement, CheckedStmtOp::Expr(sugar_slot));
        emitted.used(
            &sugar,
            ValueUse {
                implicit_conversion: Some(Box::new(ImplicitConstruct::named(ctx, "convert"))),
                ..ValueUse::default()
            },
        );
        let facts = HashMap::from([
            (
                sugar.source_span(),
                NodeFacts {
                    spelled_construction: Some(construction_slot),
                    ..NodeFacts::default()
                },
            ),
            (
                construction.source_span(),
                NodeFacts {
                    ty: Some(AstType::int(ctx)),
                    ..NodeFacts::default()
                },
            ),
        ]);
        let sealed = sealed(ctx, &emitted.0, &[statement], &facts).expect("every node was emitted");
        assert_eq!(sealed.expressions.len(), 2);
        assert!(matches!(&sealed.expressions[0].op, CheckedOp::Identifier(name, _) if name == "x"));
        assert_eq!(sealed.expressions[0].span, construction.span);
        assert!(matches!(
            &sealed.expressions[1].op,
            CheckedOp::Implicit {
                op: ImplicitOp::Construct(_),
                operand: crate::checked::CheckedNodeId(0),
            }
        ));
        assert!(matches!(
            sealed.statements.last().map(|statement| &statement.op),
            Some(CheckedStmtOp::Expr(crate::checked::CheckedNodeId(1)))
        ));
    }

    #[test]
    fn a_callable_fields_method_call_seals_as_the_invocation_of_its_read() {
        let ctx = &Context::new();
        let mut syntax = Syntax::default();
        let holder = syntax.expr(ExprKind::Identifier("holder".into()));
        let argument = syntax.expr(ExprKind::Int(1u64.into()));
        let call = syntax.expr(ExprKind::MethodCall {
            object: Box::new(holder.clone()),
            method: "callback".into(),
            args: vec![argument.clone()],
            kwargs: Vec::new(),
        });
        let statement = syntax.stmt(StmtKind::Expr(call.clone()));
        let mut emitted = Emitted::default();
        let object = emitted.expr(
            &holder,
            CheckedOp::Identifier("holder".into(), None),
            Vec::new(),
        );
        let value = emitted.expr(&argument, CheckedOp::Int(1u64.into()), Vec::new());
        let call_slot = emitted.expr(
            &call,
            CheckedOp::MethodCall {
                object,
                method: "callback".into(),
                args: vec![value],
                kwargs: Vec::new(),
                result: ResultConvention::Direct,
                selected: None,
            },
            Vec::new(),
        );
        emitted.stmt(&statement, CheckedStmtOp::Expr(call_slot));
        let facts = HashMap::from([(
            call.source_span(),
            NodeFacts {
                ty: Some(AstType::int(ctx)),
                field_invocation: Some(AstType::bool(ctx)),
                ..NodeFacts::default()
            },
        )]);
        let sealed = sealed(ctx, &emitted.0, &[statement], &facts).expect("every node was emitted");
        let ops: Vec<_> = sealed
            .expressions
            .iter()
            .map(|node| (&node.op, node.ty))
            .collect();
        assert!(
            matches!(
                ops.as_slice(),
                [
                    (CheckedOp::Identifier(..), _),
                    (
                        CheckedOp::Member {
                            object: CheckedNodeId(0),
                            field,
                            selected: None,
                        },
                        Some(callable),
                    ),
                    (CheckedOp::Int(_), _),
                    (
                        CheckedOp::Invoke {
                            callee: CheckedNodeId(1),
                            args,
                            ..
                        },
                        _,
                    ),
                ] if field == "callback" && callable.is_equal_canon(ctx, AstType::bool(ctx)) && args == &[CheckedNodeId(2)]
            ),
            "{ops:#?}"
        );
    }

    #[test]
    fn a_type_receiver_instance_call_seals_as_the_call_on_its_first_argument() {
        let ctx = &Context::new();
        let mut syntax = Syntax::default();
        let receiver_type = syntax.expr(ExprKind::Identifier("Point".into()));
        let point = syntax.expr(ExprKind::Identifier("p".into()));
        let call = syntax.expr(ExprKind::MethodCall {
            object: Box::new(receiver_type.clone()),
            method: "norm".into(),
            args: vec![point.clone()],
            kwargs: Vec::new(),
        });
        let statement = syntax.stmt(StmtKind::Expr(call.clone()));
        let mut emitted = Emitted::default();
        let object = emitted.expr(
            &receiver_type,
            CheckedOp::Identifier("Point".into(), None),
            Vec::new(),
        );
        let first = emitted.expr(&point, CheckedOp::Identifier("p".into(), None), Vec::new());
        let call_slot = emitted.expr(
            &call,
            CheckedOp::MethodCall {
                object,
                method: "norm".into(),
                args: vec![first],
                kwargs: Vec::new(),
                result: ResultConvention::Direct,
                selected: None,
            },
            Vec::new(),
        );
        emitted.stmt(&statement, CheckedStmtOp::Expr(call_slot));
        let facts = HashMap::from([(
            call.source_span(),
            NodeFacts {
                ty: Some(AstType::int(ctx)),
                receiver_from_first_argument: true,
                ..NodeFacts::default()
            },
        )]);
        let sealed = sealed(ctx, &emitted.0, &[statement], &facts).expect("every node was emitted");
        let ops: Vec<_> = sealed.expressions.iter().map(|node| &node.op).collect();
        assert!(
            matches!(
                ops.as_slice(),
                [
                    CheckedOp::Identifier(name, _),
                    CheckedOp::MethodCall {
                        object: CheckedNodeId(0),
                        args,
                        ..
                    },
                ] if name == "p" && args.is_empty()
            ),
            "{ops:#?}"
        );
    }

    #[test]
    fn an_operands_implicit_operations_wrap_it_innermost_first() {
        let ctx = &Context::new();
        let temporary = crate::checked::MaterializedTemporary {
            owner: mojito_common::owner::OwnerId(7),
            mutable: false,
        };
        let mut syntax = Syntax::default();
        let literal = syntax.expr(ExprKind::Int(5u64.into()));
        let statement = syntax.stmt(StmtKind::Expr(literal.clone()));
        let mut emitted = Emitted::default();
        let slot = emitted.expr(&literal, CheckedOp::Int(5u64.into()), Vec::new());
        emitted.stmt(&statement, CheckedStmtOp::Expr(slot));
        emitted.used(
            &literal,
            ValueUse {
                implicit_operation: Some(Box::new(ImplicitOp::Materialize {
                    target: AstType::int(ctx),
                })),
                materialized_temporary: Some(temporary),
                truthiness_condition: true,
                ..ValueUse::default()
            },
        );
        let facts = HashMap::from([(
            literal.source_span(),
            NodeFacts {
                ty: Some(AstType(int_literal(ctx, &5_i64.into()))),
                ..NodeFacts::default()
            },
        )]);
        let sealed = sealed(ctx, &emitted.0, &[statement], &facts).expect("every node was emitted");
        let ops: Vec<_> = sealed
            .expressions
            .iter()
            .map(|node| (&node.op, node.ty, node.span))
            .collect();
        assert!(matches!(
            ops.as_slice(),
            [
                (CheckedOp::Int(_), _, _),
                (
                    CheckedOp::Implicit {
                        op: ImplicitOp::Materialize { .. },
                        operand: CheckedNodeId(0),
                    },
                    Some(materialized),
                    _,
                ),
                (
                    CheckedOp::Implicit {
                        op: ImplicitOp::MaterializeTemporary(held),
                        operand: CheckedNodeId(1),
                    },
                    Some(slot),
                    _,
                ),
                (
                    CheckedOp::Implicit {
                        op: ImplicitOp::Read {
                            in_place: false,
                            by_address: true,
                        },
                        operand: CheckedNodeId(2),
                    },
                    _,
                    _,
                ),
                (
                    CheckedOp::Implicit {
                        op: ImplicitOp::Truthy(None),
                        operand: CheckedNodeId(3),
                    },
                    Some(truth),
                    span,
                ),
            ] if materialized.is_equal_canon(ctx, AstType::int(ctx))
                && *held == temporary
                && slot.is_equal_canon(ctx, AstType::int(ctx))
                && truth.is_equal_canon(ctx, AstType::bool(ctx))
                && *span == literal.span
        ));
        assert!(matches!(
            sealed.statements.last().map(|statement| &statement.op),
            Some(CheckedStmtOp::Expr(CheckedNodeId(4)))
        ));
    }

    #[test]
    fn what_a_consumers_write_ends_follows_what_the_place_itself_does() {
        let ctx = &Context::new();
        let ended = |owner: u32| interior_invalidation(ctx, owner);
        let mut syntax = Syntax::default();
        let place = syntax.expr(ExprKind::Identifier("x".to_string()));
        let statement = syntax.stmt(StmtKind::Expr(place.clone()));
        let mut emitted = Emitted::default();
        let slot = emitted.expr(&place, CheckedOp::Int(5u64.into()), Vec::new());
        emitted.stmt(&statement, CheckedStmtOp::Expr(slot));
        emitted.used(
            &place,
            ValueUse {
                written: Some(vec![ended(2), ended(3)]),
                ..ValueUse::default()
            },
        );
        let facts = HashMap::from([(
            place.source_span(),
            NodeFacts {
                interior_invalidations: Some(vec![ended(1), ended(2)]),
                ..NodeFacts::default()
            },
        )]);
        let sealed = sealed(ctx, &emitted.0, &[statement], &facts).expect("every node was emitted");
        assert_eq!(
            sealed.expressions[0].effects.invalidations,
            [ended(1), ended(2), ended(3)]
        );
    }

    #[test]
    fn a_write_back_leaves_what_its_getter_ends_to_the_getters_contract() {
        let ctx = &Context::new();
        let ended = |owner: u32| interior_invalidation(ctx, owner);
        let mut syntax = Syntax::default();
        let place = syntax.expr(ExprKind::Identifier("x".to_string()));
        let statement = syntax.stmt(StmtKind::Expr(place.clone()));
        let mut emitted = Emitted::default();
        let slot = emitted.expr(&place, CheckedOp::Int(5u64.into()), Vec::new());
        emitted.stmt(&statement, CheckedStmtOp::Expr(slot));
        let getter = contract_ending(ctx, vec![ended(2)]);
        let setter = contract_ending(ctx, Vec::new());
        let facts = HashMap::from([(
            place.source_span(),
            NodeFacts {
                interior_invalidations: Some(vec![ended(1), ended(2)]),
                ..NodeFacts::default()
            },
        )]);
        let mut of = |made: ValueUse| {
            emitted.used(&place, made);
            let sealed = sealed(ctx, &emitted.0, std::slice::from_ref(&statement), &facts);
            let sealed = sealed.expect("every node was emitted");
            sealed.expressions[0].effects.invalidations.clone()
        };
        let stored = |setter| ValueUse {
            subscript_store: Some(Box::new(CheckedSubscriptStore {
                getter: getter.clone(),
                setter,
                declares_setter: true,
                indexes: CheckedPairIndexes::default(),
                operand_ty: AstType::int(ctx),
                result_ty: AstType::int(ctx),
            })),
            ..ValueUse::default()
        };
        let written_back = ValueUse {
            subscript_write_back: Some(Box::new(CheckedSubscriptWriteBack {
                getter: getter.clone(),
                setter: setter.clone(),
                indexes: CheckedPairIndexes::default(),
                value_keyword: "value".to_string(),
                element: AstType::int(ctx),
            })),
            ..ValueUse::default()
        };
        assert_eq!(of(written_back), [ended(1)]);
        assert_eq!(of(stored(Some(setter))), [ended(1)]);
        // A reference getter is the occurrence's own call.
        assert_eq!(of(stored(None)), [ended(1), ended(2)]);
    }

    #[test]
    fn a_materialization_of_a_value_not_of_literal_type_is_no_operation_and_holds_nothing() {
        let ctx = &Context::new();
        let mut syntax = Syntax::default();
        let name = syntax.expr(ExprKind::Identifier("n".to_string()));
        let statement = syntax.stmt(StmtKind::Expr(name.clone()));
        let mut emitted = Emitted::default();
        let slot = emitted.expr(
            &name,
            CheckedOp::Identifier("n".to_string(), None),
            Vec::new(),
        );
        emitted.stmt(&statement, CheckedStmtOp::Expr(slot));
        emitted.used(
            &name,
            ValueUse {
                implicit_operation: Some(Box::new(ImplicitOp::Materialize {
                    target: AstType::int(ctx),
                })),
                materialized_temporary: Some(crate::checked::MaterializedTemporary {
                    owner: mojito_common::owner::OwnerId(7),
                    mutable: true,
                }),
                ..ValueUse::default()
            },
        );
        let facts = HashMap::from([(
            name.source_span(),
            NodeFacts {
                ty: Some(AstType::int(ctx)),
                ..NodeFacts::default()
            },
        )]);
        let sealed = sealed(ctx, &emitted.0, &[statement], &facts).expect("every node was emitted");
        assert_eq!(sealed.expressions.len(), 1);
        assert!(matches!(
            sealed.expressions[0].op,
            CheckedOp::Identifier(..)
        ));
    }

    #[test]
    fn a_root_with_no_emitted_node_is_unsealed() {
        let ctx = &Context::new();
        let Err(unsealed) = sealing(ctx, &EmittedNodes::default(), |sealing, source| {
            seal_root(sealing, source, 0, EmittedNodes::MISSING);
        }) else {
            unreachable!("a root with no node cannot seal")
        };
        assert_eq!(unsealed.count, 1);
    }

    #[test]
    fn a_declared_function_holds_its_statements_once_its_body_is_sealed() {
        let ctx = &Context::new();
        let (mut syntax, mut emitted) = (Syntax::default(), Emitted::default());
        let body = emitted.stmt(&syntax.stmt(StmtKind::Pass), CheckedStmtOp::Pass);
        let def = def_of(vec![body]);
        let slot = emitted.stmt(&syntax.stmt(StmtKind::Pass), def);
        let held = |tables: &CheckedTables, root| match &tables.statement(root)?.op {
            CheckedStmtOp::Def(def) => Some(def.body.len()),
            _ => None,
        };
        let tables = sealing(ctx, &emitted.0, |sealing, source| {
            sealing.declare(source, 0, slot);
            let root = sealing.root(0).expect("the function is declared");
            assert_eq!(held(sealing.tables(), root), Some(0));
            assert_eq!(sealing.take_closed(), [EmittedSlot::Statement(slot)]);
            seal_body(sealing, source, LoweringUnit::Function { root }, vec![body]);
            assert_eq!(held(sealing.tables(), root), Some(1));
            assert_eq!(sealing.take_closed(), [EmittedSlot::Statement(body)]);
        })
        .expect("every node was emitted");
        assert_eq!(held(&tables, tables.roots()[0]), Some(1));
    }

    #[test]
    fn a_structs_methods_are_sealed_one_at_a_time() {
        let ctx = &Context::new();
        let (mut syntax, mut emitted) = (Syntax::default(), Emitted::default());
        let methods = ["f", "g"].map(|name| {
            let body = emitted.stmt(&syntax.stmt(StmtKind::Pass), CheckedStmtOp::Pass);
            CheckedMethod {
                name: name.to_string(),
                registered: name.to_string(),
                symbol: String::new(),
                signature: CheckedSignature::default(),
                has_self: true,
                self_convention: None,
                params: Vec::new(),
                positional_only: None,
                keyword_only: None,
                raises: false,
                where_clauses: Vec::new(),
                body: vec![body],
                provenance: MethodProvenance::Source,
                inline: InlineLevel::Automatic,
            }
        });
        let declaration = CheckedStmtOp::Struct(Box::new(CheckedStruct {
            name: "S".to_string(),
            conforms: Vec::new(),
            conformance_conditions: Vec::new(),
            where_clauses: Vec::new(),
            fields: Vec::new(),
            associated: Vec::new(),
            methods: methods.to_vec(),
            fieldwise_init: false,
            transparent_wrapper: false,
        }));
        let slot = emitted.stmt(&syntax.stmt(StmtKind::Pass), declaration);
        sealing(ctx, &emitted.0, |sealing, source| {
            sealing.declare(source, 0, slot);
            let root = sealing.owner(None, "S").expect("the struct is declared");
            seal_body(
                sealing,
                source,
                LoweringUnit::Method {
                    index: 1,
                    root,
                    member: 1,
                },
                methods[1].body.clone(),
            );
            let node = sealing.tables().statement(root).expect("it is a node");
            let CheckedStmtOp::Struct(declaration) = &node.op else {
                unreachable!("a struct seals as one")
            };
            assert_eq!(
                (declaration.methods.iter())
                    .map(|method| method.body.len())
                    .collect::<Vec<_>>(),
                [0, 1]
            );
        })
        .expect("every node was emitted");
    }

    #[test]
    fn a_body_the_check_never_entered_is_unsealed() {
        let ctx = &Context::new();
        let Err(unsealed) = sealing(ctx, &EmittedNodes::default(), |sealing, _| {
            sealing.miss_body();
        }) else {
            unreachable!("a missed body cannot seal")
        };
        assert_eq!(unsealed.count, 1);
    }

    #[test]
    fn a_wrappers_body_is_placed_by_its_index() {
        let ctx = &Context::new();
        let wrapper = CheckedDefaultWrapper {
            module: None,
            declaration: "S".to_string(),
            method: "f".to_string(),
            method_index: 0,
            lowered_name: "S.f".to_string(),
            member: "T.f".to_string(),
            self_convention: None,
            params: Vec::new(),
            positional_only: None,
            keyword_only: None,
            signature: crate::checked::CheckedSignature::default(),
        };
        let mut emitted = Emitted::default();
        let slot = emitted.stmt(&Syntax::default().stmt(StmtKind::Pass), CheckedStmtOp::Pass);
        let unit = LoweringUnit::Wrapper {
            root: CheckedStmtId(0),
            wrapper: &wrapper,
            index: 0,
        };
        let tables = sealing(ctx, &emitted.0, |sealing, source| {
            seal_body(sealing, source, unit, vec![slot]);
        })
        .expect("every node was emitted");
        assert_eq!(tables.wrapper_roots(0), &[CheckedStmtId(0)]);
    }

    /// An open statement's node holds the parts sealed so far, in the place it
    /// keeps once it is closed, and no other part.
    #[test]
    fn a_published_statement_holds_the_parts_sealed_so_far() {
        let ctx = &Context::new();
        let (mut syntax, mut emitted) = (Syntax::default(), Emitted::default());
        let cond = emitted.expr(
            &syntax.expr(ExprKind::Bool(true)),
            CheckedOp::Bool(true),
            Vec::new(),
        );
        let [first, second, last] =
            [(); 3].map(|()| emitted.stmt(&syntax.stmt(StmtKind::Pass), CheckedStmtOp::Pass));
        let op = CheckedStmtOp::While {
            cond: CheckedCondition::Expr(cond),
            body: vec![first, second],
            orelse: Some(vec![last]),
        };
        let slot = emitted.stmt(&syntax.stmt(StmtKind::Pass), op);
        let parts = |sealing: &Sealing, id| {
            let node = sealing.tables().statement(id).expect("it has its place");
            (node.op.parts().into_iter())
                .map(StmtPart::is_emitted)
                .collect::<Vec<_>>()
        };
        sealing(ctx, &emitted.0, |sealing, source| {
            let mut open = sealing.open(source, slot).expect("a compound statement");
            let id = open.node().id;
            sealing.publish(&open);
            assert_eq!(parts(sealing, id), [false; 4]);
            sealing.expression(source, &mut open, cond);
            let held = sealing.statement(source, first);
            open.hold(first, held);
            sealing.reshape(source, &mut open);
            sealing.publish(&open);
            assert_eq!(parts(sealing, id), [true, true, false, false]);
            for slot in [second, last] {
                let held = sealing.statement(source, slot);
                open.hold(slot, held);
            }
            assert_eq!(sealing.close(open), id);
            assert_eq!(parts(sealing, id), [true; 4]);
        })
        .expect("every node was emitted");
    }

    #[test]
    fn a_display_seals_as_what_its_consumer_constructs_marked_as_a_displays() {
        let ctx = &Context::new();
        for (op, display) in [
            (
                CheckedOp::ListLit(Vec::new(), ResultConvention::default(), None),
                true,
            ),
            (CheckedOp::Int(5u64.into()), false),
        ] {
            let mut syntax = Syntax::default();
            let construction = syntax.expr(ExprKind::Identifier("x".to_string()));
            let sugar = syntax.expr(ExprKind::ListLit(Vec::new()));
            let statement = syntax.stmt(StmtKind::Expr(sugar.clone()));
            let mut emitted = Emitted::default();
            let sugar_slot = emitted.expr(&sugar, op, Vec::new());
            let construction_slot = emitted.expr(
                &construction,
                CheckedOp::Identifier("x".to_string(), None),
                Vec::new(),
            );
            emitted.stmt(&statement, CheckedStmtOp::Expr(sugar_slot));
            emitted.used(
                &sugar,
                ValueUse {
                    construction: Some(construction_slot),
                    ..ValueUse::default()
                },
            );
            emitted.used(
                &construction,
                ValueUse {
                    implicit_conversion: Some(Box::new(ImplicitConstruct::named(ctx, "convert"))),
                    ..ValueUse::default()
                },
            );
            let sealed = sealed(ctx, &emitted.0, &[statement], &HashMap::new())
                .expect("every node was emitted");
            assert_eq!(sealed.expressions.len(), 2);
            let made = &sealed.expressions[0].op;
            assert!(matches!(made, CheckedOp::Identifier(name, _) if name == "x"));
            assert_eq!(made.callee().is_some_and(|callee| callee.display), display);
        }
    }

    #[test]
    fn a_spelled_construction_on_an_unsubstituted_op_is_unsealed() {
        let ctx = &Context::new();
        let mut syntax = Syntax::default();
        let construction = syntax.expr(ExprKind::Identifier("x".to_string()));
        let sugar = syntax.expr(ExprKind::Identifier("s".to_string()));
        let statement = syntax.stmt(StmtKind::Expr(sugar.clone()));
        let mut emitted = Emitted::default();
        let sugar_slot = emitted.expr(&sugar, CheckedOp::None, Vec::new());
        let construction_slot = emitted.expr(
            &construction,
            CheckedOp::Identifier("x".to_string(), None),
            Vec::new(),
        );
        emitted.stmt(&statement, CheckedStmtOp::Expr(sugar_slot));
        let facts = HashMap::from([(
            sugar.source_span(),
            NodeFacts {
                spelled_construction: Some(construction_slot),
                ..NodeFacts::default()
            },
        )]);
        let Err(unsealed) = sealed(ctx, &emitted.0, &[statement], &facts) else {
            unreachable!("an emitted slot cannot reach the sealed tables as a record")
        };
        assert_eq!(unsealed.count, 1);
        assert_eq!(unsealed.first, Some(sugar.source_span()));
    }

    #[test]
    fn a_compound_statement_sealed_by_its_parts_is_the_one_sealed_whole() {
        struct Nodes(Syntax, Emitted);
        impl Nodes {
            fn value(&mut self) -> CheckedNodeId {
                let syntax = self.0.expr(ExprKind::Bool(true));
                self.1.expr(&syntax, CheckedOp::Bool(true), Vec::new())
            }
            fn stmt(&mut self, op: CheckedStmtOp) -> CheckedStmtId {
                self.1.stmt(&self.0.stmt(StmtKind::Pass), op)
            }
            fn leaf(&mut self) -> CheckedStmtId {
                let value = self.value();
                self.stmt(CheckedStmtOp::Expr(value))
            }
            fn case(&mut self) -> CheckedMatchCase {
                CheckedMatchCase {
                    commands: Vec::new(),
                    reads: Vec::new(),
                    guard: Some(self.value()),
                    condition: None,
                    condition_value: None,
                    body: vec![self.leaf(), self.leaf()],
                    unreachable: false,
                }
            }
        }
        let ctx = &Context::new();
        let mut nodes = Nodes(Syntax::default(), Emitted::default());
        let branches = CheckedStmtOp::If {
            branches: (0..2)
                .map(|_| (CheckedCondition::Expr(nodes.value()), vec![nodes.leaf()]))
                .collect(),
            orelse: Some(vec![nodes.leaf()]),
        };
        let cases = CheckedStmtOp::Match {
            anchor: None,
            cases: vec![nodes.case(), nodes.case()],
            emission: MatchEmission::default(),
        };
        let innermost = nodes.leaf();
        let within = vec![nodes.leaf(), nodes.stmt(def_of(vec![innermost]))];
        let nested = CheckedStmtOp::Def(Box::new(CheckedDef {
            params: vec![CheckedFnParam {
                name: "x".to_string(),
                default: Some(nodes.value()),
                kind: ParamKind::Regular,
                convention: None,
            }],
            where_clauses: vec![nodes.value()],
            ..declared(within)
        }));
        let handled = CheckedStmtOp::Try {
            body: vec![nodes.stmt(branches), nodes.leaf()],
            handlers: vec![CheckedExcept {
                name: None,
                binding: None,
                error_ty: None,
                raises: Vec::new(),
                body: vec![nodes.stmt(cases)],
            }],
            orelse: Some(vec![nodes.stmt(nested)]),
            finalbody: Some(vec![nodes.leaf()]),
            forwards: Vec::new(),
        };
        let managed = CheckedStmtOp::With {
            items: (0..2)
                .map(|_| CheckedWithItem {
                    context: nodes.value(),
                    var: None,
                })
                .collect(),
            body: vec![nodes.stmt(handled)],
        };
        let unrolled = CheckedStmtOp::ComptimeFor {
            var: "i".to_string(),
            iter: nodes.value(),
            body: vec![nodes.stmt(managed), nodes.leaf()],
            iteration: None,
        };
        let root = nodes.stmt(unrolled);
        let emitted = nodes.1.0;
        let seal = |step: fn(&mut Sealing, SealSource<'_>, CheckedStmtId) -> CheckedStmtId| {
            let mut closed = Vec::new();
            let tables = sealing(ctx, &emitted, |sealing, source| {
                let id = step(sealing, source, root);
                sealing.place_root(0, vec![id]);
                closed = sealing.take_closed();
            })
            .expect("every node was emitted");
            (
                format!("{:?} {:?}", tables.expressions, tables.statements),
                tables.roots().to_vec(),
                closed.into_iter().collect::<HashSet<_>>(),
            )
        };
        let whole = seal(Sealing::statement);
        assert_eq!(
            whole.2.len(),
            emitted.expressions.len() + emitted.statements.len()
        );
        assert_eq!(seal(stepped), whole);
    }

    /// A statement of a nested `def`'s body captures a name the `def`'s list does
    /// not hold, which the `def`'s own node has once it is read again.
    #[test]
    fn a_nested_def_holds_what_its_body_captured_while_it_was_open() {
        let ctx = &Context::new();
        let (mut syntax, mut emitted) = (Syntax::default(), Emitted::default());
        let pass = emitted.stmt(&syntax.stmt(StmtKind::Pass), CheckedStmtOp::Pass);
        let root = emitted.stmt(&syntax.stmt(StmtKind::Pass), def_of(vec![pass]));
        let opened = emitted.0;
        let mut captured = opened.clone();
        captured.statements[root.0 as usize].facts = Some(Box::new(NodeFacts {
            captures: Some(vec![CheckedCapture {
                name: "k".to_string(),
                binding: OwnerId(3),
                ty: AstType::int(ctx),
                kind: CaptureKind::Imm,
                origins: Vec::new(),
                binds_reference: false,
                listed: false,
            }]),
            ..NodeFacts::default()
        }));
        let sealed = |step: &dyn Fn(&mut Sealing, SealSource<'_>) -> CheckedStmtId| {
            let tables = sealing(ctx, &captured, |sealing, source| {
                let id = step(sealing, source);
                sealing.place_root(0, vec![id]);
            })
            .expect("every node was emitted");
            format!("{:?}", tables.statements)
        };
        let by_parts = sealed(&|sealing, source| {
            let before = SealSource {
                emitted: &opened,
                ..source
            };
            let mut open = sealing.open(before, root).expect("a `def` has a suite");
            sealing.publish(&open);
            let statement = sealing.statement(before, pass);
            open.hold(pass, statement);
            sealing.reshape(source, &mut open);
            sealing.close(open)
        });
        assert!(by_parts.contains("listed: false"), "{by_parts}");
        assert_eq!(
            by_parts,
            sealed(&|sealing, source| sealing.statement(source, root))
        );
    }

    #[test]
    fn a_match_plan_seals_the_nodes_it_names() {
        let ctx = &Context::new();
        let mut syntax = Syntax::default();
        let unused = syntax.expr(ExprKind::Identifier("unused".to_string()));
        let test = syntax.expr(ExprKind::Bool(true));
        let anchor = syntax.stmt(StmtKind::Pass);
        let read = syntax.stmt(StmtKind::Pass);
        let bind = syntax.stmt(StmtKind::Pass);
        let body = syntax.stmt(StmtKind::Pass);
        let statement = syntax.stmt(StmtKind::Pass);
        let mut emitted = Emitted::default();
        emitted.expr(
            &unused,
            CheckedOp::Identifier("unused".to_string(), None),
            Vec::new(),
        );
        let test_slot = emitted.expr(&test, CheckedOp::Bool(true), Vec::new());
        let bind_slot = emitted.stmt(&bind, CheckedStmtOp::Pass);
        let read_slot = emitted.stmt(&read, CheckedStmtOp::Pass);
        let anchor_slot = emitted.stmt(&anchor, CheckedStmtOp::Pass);
        let body_slot = emitted.stmt(&body, CheckedStmtOp::Pass);
        emitted.stmt(
            &statement,
            CheckedStmtOp::Match {
                anchor: None,
                cases: vec![CheckedMatchCase {
                    commands: Vec::new(),
                    reads: Vec::new(),
                    guard: None,
                    condition: None,
                    condition_value: None,
                    body: vec![body_slot],
                    unreachable: false,
                }],
                emission: MatchEmission::default(),
            },
        );
        let facts = HashMap::from([(
            statement.source_span(),
            NodeFacts {
                match_plan: Some(MatchPlan {
                    anchor: Some(anchor_slot),
                    cases: vec![vec![
                        CheckedCommand::Equal {
                            test: test_slot,
                            reads: vec![0],
                        },
                        CheckedCommand::Bind {
                            declaration: bind_slot,
                            reads: Vec::new(),
                        },
                    ]],
                    reads: vec![vec![CheckedPathRead {
                        path: 0,
                        declaration: read_slot,
                    }]],
                    emission: MatchEmission::default(),
                    conditions: Vec::new(),
                    concluded: true,
                    unreachable: vec![false],
                }),
                ..NodeFacts::default()
            },
        )]);
        let sealed = sealed(ctx, &emitted.0, &[statement], &facts).expect("every node was emitted");
        let Some(CheckedStmtOp::Match {
            anchor: Some(sealed_anchor),
            cases,
            ..
        }) = (sealed.statement(sealed.roots()[0])).map(|statement| &statement.op)
        else {
            unreachable!("the root seals as a match with its plan's anchor")
        };
        let statement_span =
            |id: crate::checked::CheckedStmtId| sealed.statements[id.0 as usize].span;
        assert_eq!(statement_span(*sealed_anchor), anchor.span);
        let [
            CheckedCommand::Equal {
                test: sealed_test, ..
            },
            CheckedCommand::Bind {
                declaration: sealed_bind,
                ..
            },
        ] = cases[0].commands.as_slice()
        else {
            unreachable!("the case holds its plan's commands")
        };
        assert_ne!(*sealed_test, test_slot);
        assert_eq!(sealed.expressions[sealed_test.0 as usize].span, test.span);
        assert_eq!(statement_span(*sealed_bind), bind.span);
        assert_eq!(statement_span(cases[0].reads[0].declaration), read.span);
    }

    #[test]
    fn a_borrow_copy_and_uncopied_load_wrap_their_place_and_keep_it() {
        let ctx = &Context::new();
        let mut syntax = Syntax::default();
        let name = syntax.expr(ExprKind::Identifier("x".to_string()));
        let statement = syntax.stmt(StmtKind::Expr(name.clone()));
        let mut emitted = Emitted::default();
        let slot = emitted.expr(
            &name,
            CheckedOp::Identifier("x".to_string(), None),
            Vec::new(),
        );
        emitted.stmt(&statement, CheckedStmtOp::Expr(slot));
        emitted.used(
            &name,
            ValueUse {
                loaded: true,
                copied: true,
                borrowed: Some(true),
                ..ValueUse::default()
            },
        );
        let facts = HashMap::from([(
            name.source_span(),
            NodeFacts {
                ty: Some(AstType::int(ctx)),
                place_ty: Some(AstType::int(ctx)),
                ..NodeFacts::default()
            },
        )]);
        let sealed = sealed(ctx, &emitted.0, &[statement], &facts).expect("every node was emitted");
        let ops: Vec<_> = sealed.expressions.iter().map(|node| &node.op).collect();
        assert!(matches!(
            ops.as_slice(),
            [
                CheckedOp::Identifier(..),
                CheckedOp::Implicit {
                    op: ImplicitOp::LoadNoCopy,
                    operand: CheckedNodeId(0),
                },
                CheckedOp::Implicit {
                    op: ImplicitOp::Copy,
                    operand: CheckedNodeId(1),
                },
                CheckedOp::Implicit {
                    op: ImplicitOp::Borrow { mutable: true },
                    operand: CheckedNodeId(2),
                },
            ]
        ));
        assert!(sealed.expressions[1..].iter().all(|node| {
            node.place_ty
                .is_some_and(|place| place.is_equal_canon(ctx, AstType::int(ctx)))
                && node.category == sealed.expressions[0].category
        }));
        assert_eq!(sealed.held(CheckedNodeId(3)), CheckedNodeId(0));
    }

    /// The ops of a name of `facts`, sealed, whose consumer makes `made` of it.
    fn consumed(ctx: &Context, facts: NodeFacts, made: ValueUse) -> Vec<CheckedOp> {
        let mut syntax = Syntax::default();
        let name = syntax.expr(ExprKind::Identifier("x".to_string()));
        let statement = syntax.stmt(StmtKind::Expr(name.clone()));
        let mut emitted = Emitted::default();
        let slot = emitted.expr(
            &name,
            CheckedOp::Identifier("x".to_string(), None),
            Vec::new(),
        );
        emitted.stmt(&statement, CheckedStmtOp::Expr(slot));
        emitted.used(&name, made);
        let facts = HashMap::from([(name.source_span(), facts)]);
        let sealed = sealed(ctx, &emitted.0, &[statement], &facts).expect("every node was emitted");
        sealed
            .expressions
            .iter()
            .map(|node| node.op.clone())
            .collect()
    }

    #[test]
    fn a_value_read_as_a_constant_is_under_it_and_its_borrow_over_it() {
        let ctx = &Context::new();
        let facts = NodeFacts {
            ty: Some(AstType::bool(ctx)),
            ..NodeFacts::default()
        };
        let made = ValueUse {
            constant: Some(ParamKey::boolean(ctx, true).into()),
            borrowed: Some(false),
            ..ValueUse::default()
        };
        assert!(matches!(
            consumed(ctx, facts, made).as_slice(),
            [
                CheckedOp::Identifier(..),
                CheckedOp::ParamConstant {
                    lifted: Some(CheckedNodeId(0)),
                    ..
                },
                CheckedOp::Implicit {
                    op: ImplicitOp::Borrow { mutable: false },
                    operand: CheckedNodeId(1),
                },
            ]
        ));
    }

    #[test]
    fn a_constant_read_as_one_of_its_type_is_that_constant() {
        let ctx = &Context::new();
        let constant = ParamKey::boolean(ctx, true);
        let facts = NodeFacts {
            ty: Some(AstType::bool(ctx)),
            operation: Some(Box::new(DecidedOp::ParamConstant {
                value: constant.into(),
            })),
            ..NodeFacts::default()
        };
        let made = ValueUse {
            constant: Some(constant.into()),
            ..ValueUse::default()
        };
        assert!(matches!(
            consumed(ctx, facts, made).as_slice(),
            [CheckedOp::ParamConstant { lifted: None, .. }]
        ));
    }

    #[test]
    fn a_literal_constants_conversion_wraps_it_as_a_literals_does() {
        let ctx = &Context::new();
        let literal = ParamKey::int_literal(ctx, &3_i64.into());
        let facts = NodeFacts {
            ty: Some(AstType(int_literal(ctx, &3_i64.into()))),
            operation: Some(Box::new(DecidedOp::ParamConstant {
                value: literal.into(),
            })),
            ..NodeFacts::default()
        };
        let made = ValueUse {
            implicit_operation: Some(Box::new(ImplicitOp::Materialize {
                target: AstType::int(ctx),
            })),
            ..ValueUse::default()
        };
        assert!(matches!(
            consumed(ctx, facts, made).as_slice(),
            [
                CheckedOp::ParamConstant { lifted: None, .. },
                CheckedOp::Implicit {
                    op: ImplicitOp::Materialize { .. },
                    operand: CheckedNodeId(0),
                },
            ]
        ));
    }

    #[test]
    fn an_arguments_passing_wraps_it_outside_its_conversion() {
        let ctx = &Context::new();
        let mut syntax = Syntax::default();
        let name = syntax.expr(ExprKind::Identifier("x".to_string()));
        let statement = syntax.stmt(StmtKind::Expr(name.clone()));
        let mut emitted = Emitted::default();
        let slot = emitted.expr(
            &name,
            CheckedOp::Identifier("x".to_string(), None),
            Vec::new(),
        );
        emitted.used(
            &name,
            ValueUse {
                call_place_use: true,
                borrowed_read_call_place: true,
                register_passable_read: true,
                consumed_receiver: true,
                ..ValueUse::default()
            },
        );
        emitted.stmt(&statement, CheckedStmtOp::Expr(slot));
        let facts = HashMap::from([(
            name.source_span(),
            NodeFacts {
                ty: Some(AstType::int(ctx)),
                place_ty: Some(AstType::int(ctx)),
                ..NodeFacts::default()
            },
        )]);
        let sealed = sealed(ctx, &emitted.0, &[statement], &facts).expect("every node was emitted");
        let ops: Vec<_> = sealed.expressions.iter().map(|node| &node.op).collect();
        assert!(matches!(
            ops.as_slice(),
            [
                CheckedOp::Identifier(..),
                CheckedOp::Implicit {
                    op: ImplicitOp::Retain,
                    operand: CheckedNodeId(0),
                },
                CheckedOp::Implicit {
                    op: ImplicitOp::Read {
                        in_place: true,
                        by_address: false,
                    },
                    operand: CheckedNodeId(1),
                },
                CheckedOp::Implicit {
                    op: ImplicitOp::Consume { by_address: true },
                    operand: CheckedNodeId(2),
                },
            ]
        ));
        assert_eq!(sealed.held(CheckedNodeId(3)), CheckedNodeId(0));
    }

    #[test]
    fn a_results_convention_is_its_ops_and_a_conditionals_its_merge() {
        let ctx = &Context::new();
        let mut syntax = Syntax::default();
        let call = syntax.expr(ExprKind::Identifier("f".to_string()));
        let then_branch = syntax.expr(ExprKind::Identifier("a".to_string()));
        let else_branch = syntax.expr(ExprKind::Identifier("b".to_string()));
        let conditional = syntax.expr(ExprKind::Identifier("c".to_string()));
        let statement = syntax.stmt(StmtKind::Expr(conditional.clone()));
        let mut emitted = Emitted::default();
        let call_slot = emitted.expr(
            &call,
            CheckedOp::Call {
                name: "f".to_string(),
                param_args: Vec::new(),
                args: Vec::new(),
                kwargs: Vec::new(),
                result: ResultConvention::Direct,
                selected: None,
            },
            Vec::new(),
        );
        let then_slot = emitted.expr(
            &then_branch,
            CheckedOp::Identifier("a".to_string(), None),
            Vec::new(),
        );
        let else_slot = emitted.expr(
            &else_branch,
            CheckedOp::Identifier("b".to_string(), None),
            Vec::new(),
        );
        let slot = emitted.expr(
            &conditional,
            CheckedOp::IfExpr {
                cond: call_slot,
                then_branch: then_slot,
                else_branch: else_slot,
                result: ResultConvention::Direct,
                comptime: None,
            },
            Vec::new(),
        );
        emitted.stmt(&statement, CheckedStmtOp::Expr(slot));
        let facts = HashMap::from([
            (
                call.source_span(),
                NodeFacts {
                    indirect_result: true,
                    ..NodeFacts::default()
                },
            ),
            (
                conditional.source_span(),
                NodeFacts {
                    indirect_result: true,
                    register_passable_result: true,
                    ..NodeFacts::default()
                },
            ),
        ]);
        let sealed = sealed(ctx, &emitted.0, &[statement], &facts).expect("every node was emitted");
        let results: Vec<_> = sealed
            .expressions
            .iter()
            .filter_map(|node| node.op.result())
            .collect();
        assert_eq!(
            results,
            [ResultConvention::Slot, ResultConvention::Direct],
            "a call's slot is its callee's, a conditional's its proven merge"
        );
    }

    #[test]
    fn a_transfer_carries_its_verdict_and_a_lent_one_none() {
        let ctx = &Context::new();
        let mut syntax = Syntax::default();
        let name = syntax.expr(ExprKind::Identifier("x".to_string()));
        let transfer = syntax.expr(ExprKind::Transfer(Box::new(name.clone())));
        let statement = syntax.stmt(StmtKind::Expr(transfer.clone()));
        let verdict = |facts: NodeFacts, made: ValueUse| {
            let mut emitted = Emitted::default();
            let operand = emitted.expr(
                &name,
                CheckedOp::Identifier("x".to_string(), None),
                Vec::new(),
            );
            let slot = emitted.expr(
                &transfer,
                CheckedOp::Transfer {
                    value: operand,
                    verdict: None,
                },
                Vec::new(),
            );
            emitted.stmt(&statement, CheckedStmtOp::Expr(slot));
            emitted.used(&transfer, made);
            let facts = HashMap::from([(transfer.source_span(), facts)]);
            let sealed = sealed(ctx, &emitted.0, std::slice::from_ref(&statement), &facts)
                .expect("every node was emitted");
            match sealed.expressions[1].op {
                CheckedOp::Transfer { verdict, .. } => verdict,
                _ => None,
            }
        };
        assert_eq!(
            verdict(NodeFacts::default(), ValueUse::default()),
            Some(TransferVerdict::PlaceMove)
        );
        assert_eq!(
            verdict(
                NodeFacts {
                    transfer_verdict: Some(TransferVerdict::TrivialCopy),
                    ..NodeFacts::default()
                },
                ValueUse::default()
            ),
            Some(TransferVerdict::TrivialCopy)
        );
        assert_eq!(
            verdict(
                NodeFacts::default(),
                ValueUse {
                    destroyed: true,
                    ..ValueUse::default()
                }
            ),
            Some(TransferVerdict::Destroy)
        );
        assert_eq!(
            verdict(
                NodeFacts::default(),
                ValueUse {
                    borrowed_read_call_place: true,
                    ..ValueUse::default()
                }
            ),
            None
        );
    }
}
