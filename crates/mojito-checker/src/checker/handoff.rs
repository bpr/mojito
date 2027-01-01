//! What the check hands on: its bodies, and the checked program they assemble
//! into.
//!
//! A body is taken where its check ends ([`OpenBody`]), a statement at a time
//! and a compound one a part at a time: each part is sealed, its closures are
//! lifted, and what it nests is declared, before the next is sealed. Its ops
//! are then built ([`super::emission`]).

use super::Checker;
use mojito_ast::ast::{Stmt, StmtKind};
use mojito_checked::checked::{
    CheckedDefaultWrapper, CheckedProgram, CheckedStmtId, CheckedStmtOp, DeclarationSites,
    DeclarationTables, OccurrenceIndex, Signatures, SiteTypes,
};
use mojito_checked::closure_uses::{BodyLift, ClosureLift};
use mojito_checked::emitted::{EmittedNodes, SealSource, Sealing};
use mojito_checked::steps::{Reach, StmtPart, Suites};
use mojito_checked::unit::{CheckedBody, LoweringUnit};
use mojito_common::error::TypeError;
use mojito_emit::{DeclaredPart, OpenEmission, ProgramEmitter};
use pliron::context::Context;
use std::collections::HashMap;
use std::sync::Arc;

/// The bodies the check has sealed.
#[derive(Default)]
pub(super) struct SealedBodies {
    pub(super) sealing: Sealing,
    pub(super) wrappers: Vec<CheckedDefaultWrapper>,
    /// The first closure no lift could type.
    unlifted: Option<String>,
    /// The module initializer, whose statements lie between the module's
    /// declarations, and those sealed so far.
    initializer: Option<(OpenBody, Vec<CheckedStmtId>)>,
}

impl SealedBodies {
    /// Whether a body was not sealed whole, which the check reports.
    pub(super) const fn is_incomplete(&self) -> bool {
        self.unlifted.is_some() || self.sealing.is_incomplete()
    }
}

/// A body taken a statement at a time: what its lift and its declarations know
/// between two of its statements.
struct OpenBody {
    /// `None` once its parameters' defaults could not be lifted.
    lift: Option<BodyLift>,
    /// `None` when the check emits nothing, or the body is not among the
    /// program's.
    emission: Option<OpenEmission>,
    /// How its next statement is reached.
    suites: Suites,
}

/// What the check's structs hand on beside their nodes.
pub(super) struct StructTables {
    pub(super) destructors: HashMap<String, HashMap<String, bool>>,
    pub(super) provided_defaults: HashMap<String, Vec<(String, usize)>>,
    pub(super) modules: HashMap<String, String>,
}

impl Checker<'_> {
    /// The checked program: the sealed tables beside the declaration-level
    /// ones.
    pub(crate) fn into_program(self) -> Result<CheckedProgram, TypeError> {
        debug_assert!(
            (self.lifted_expressions.borrow().keys())
                .all(|lifted| !self.emitter.borrow().holds(lifted)),
            "a body's lifted applications are recorded when its check ends"
        );
        let ctx = &*self.ctx;
        let structs = self.struct_tables();
        let trait_members = self.checked_trait_members();
        let emitted = self.emitter.take().into_nodes();
        let occurrences = OccurrenceIndex::recorded(&emitted);
        let tables = self
            .sealed
            .sealing
            .finish()
            .map_err(|unsealed| TypeError::InvariantViolation(unsealed.to_string()))?;
        if let Some(error) = self.sealed.unlifted {
            return Err(TypeError::InvariantViolation(error));
        }
        Ok(CheckedProgram::new(
            ctx,
            tables,
            DeclarationSites {
                checked_types: self.declaration_types.into_inner().into_inner(),
                generic_parameters: self.generic_parameters.into_inner().into_inner(),
                declaration_effects: self.declaration_effects.into_inner().into_inner(),
                declaration_symbols: self.declaration_symbols.into_inner(),
            },
            occurrences,
            DeclarationTables {
                explicit_destroy_types: self.explicit_destroy_types,
                struct_destructors: structs.destructors,
                provided_defaults: structs.provided_defaults,
                struct_modules: structs.modules,
                conformances: self.conformances,
                overloads: Arc::clone(&self.overload_sets),
                constants: Arc::clone(&self.program_constants),
                default_wrappers: self.sealed.wrappers,
                trait_members,
            },
        ))
    }

    /// The tables of the program's structs, a closure's storage among them
    /// once its body is lifted.
    pub(super) fn struct_tables(&self) -> StructTables {
        let own = self.structs.own();
        StructTables {
            destructors: (own.iter())
                .filter(|(_, info)| !info.explicit_destructors.is_empty())
                .map(|(name, info)| (name.clone(), info.explicit_destructors.clone()))
                .collect(),
            provided_defaults: (own.iter())
                .filter(|(_, info)| !info.provided_defaults.is_empty())
                .map(|(name, info)| (name.clone(), info.provided_defaults.clone()))
                .collect(),
            modules: (own.iter())
                .map(|(name, info)| (name.clone(), info.module.clone()))
                .collect(),
        }
    }

    /// Seal every declaration of `stmts`, before the first body.
    pub(super) fn seal_declarations(&mut self, stmts: &[Stmt]) {
        for (position, stmt) in stmts.iter().enumerate() {
            if matches!(
                stmt.kind,
                StmtKind::Def { .. } | StmtKind::Struct { .. } | StmtKind::Trait { .. }
            ) {
                let slot = self.emitter.get_mut().enter_statement(stmt);
                let slot = slot.unwrap_or(EmittedNodes::MISSING);
                self.seal_with(|sealing, source| sealing.declare(source, position, slot));
            }
        }
        let mut wrappers = self.checked_default_wrappers();
        self.seal_with(|_, source| {
            for wrapper in &mut wrappers {
                wrapper.signature = source.signatures.method(
                    wrapper.module.as_ref(),
                    &wrapper.declaration,
                    wrapper.method_index,
                    wrapper.params.len(),
                );
            }
        });
        self.sealed.wrappers = wrappers;
    }

    /// Seal root `position`, `stmt`, whose check has ended: a function's
    /// body, or a statement that declares none.
    pub(super) fn seal_root(&mut self, position: usize, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Def { .. } => {
                if let Some(root) = self.sealed.sealing.root(position) {
                    self.seal_body(LoweringUnit::Function { root });
                }
            }
            StmtKind::Struct { .. } | StmtKind::Trait { .. } => {
                if let Some(root) = self.sealed.sealing.root(position) {
                    self.emit_bodiless(root);
                }
            }
            _ => {
                let slot = self.emitter.get_mut().enter_statement(stmt);
                let slot = slot.unwrap_or(EmittedNodes::MISSING);
                let slots = self.seal_with(|_, source| Sealing::root_statements(source, slot));
                if matches!(stmt.kind, StmtKind::Comptime { .. }) {
                    self.seal_constant(position, &slots);
                } else {
                    let (mut body, mut statements) =
                        (self.sealed.initializer.take()).unwrap_or_else(|| self.open_initializer());
                    let sealed = self.take_statements(&mut body, &slots);
                    statements.extend(&sealed);
                    self.sealed.initializer = Some((body, statements));
                    self.sealed.sealing.place_root(position, sealed);
                }
            }
        }
    }

    /// Seal method `index` of the struct or trait `declaration`. One a body
    /// declares is sealed with that body.
    pub(super) fn seal_member(&mut self, module: Option<&String>, declaration: &str, index: usize) {
        let Some(root) = self.sealed.sealing.owner(module, declaration) else {
            return;
        };
        let is_trait = (self.sealed.sealing.tables().statement(root))
            .is_some_and(|node| matches!(node.op, CheckedStmtOp::Trait(_)));
        self.seal_body(if is_trait {
            LoweringUnit::TraitMember {
                index,
                root,
                member: index,
            }
        } else {
            LoweringUnit::Method {
                index,
                root,
                member: index,
            }
        });
    }

    /// Seal the body of default wrapper `index`.
    pub(super) fn seal_wrapper(&mut self, index: usize) {
        let wrappers = std::mem::take(&mut self.sealed.wrappers);
        if let Some(wrapper) = wrappers.get(index) {
            self.seal_body(LoweringUnit::Wrapper {
                root: CheckedStmtId(0),
                wrapper,
                index,
            });
        }
        self.sealed.wrappers = wrappers;
    }

    /// Emit the module initializer, whose statements are all sealed.
    pub(super) fn seal_initializer(&mut self) {
        let (body, statements) =
            (self.sealed.initializer.take()).unwrap_or_else(|| self.open_initializer());
        self.emit_body(&body, |emitter, ctx, checked, body| {
            emitter.emit_initializer(ctx, checked, body, &statements);
        });
    }

    /// Seal the module constant whose emitted statements are `slots`, root
    /// `position`, and emit what its value lifts.
    fn seal_constant(&mut self, position: usize, slots: &[CheckedStmtId]) {
        let mut body = OpenBody {
            lift: Some(BodyLift::initializer(self.ctx)),
            emission: self.with_emitter(|_, ctx, _| ProgramEmitter::open_constant(ctx, position)),
            suites: Suites::body(),
        };
        let sealed = self.take_statements(&mut body, slots);
        let root = sealed.first().copied();
        self.sealed.sealing.place_root(position, sealed);
        if let Some(root) = root {
            self.emit_body(&body, |emitter, ctx, checked, body| {
                emitter.emit(ctx, checked, body, LoweringUnit::Constant { root });
            });
        }
    }

    fn open_initializer(&mut self) -> (OpenBody, Vec<CheckedStmtId>) {
        let body = OpenBody {
            lift: Some(BodyLift::initializer(self.ctx)),
            emission: self.with_emitter(|_, ctx, _| ProgramEmitter::open_initializer(ctx)),
            suites: Suites::body(),
        };
        (body, Vec::new())
    }

    /// Seal the body `unit` names into the declaration that holds it, a
    /// statement at a time, and emit it.
    fn seal_body(&mut self, unit: LoweringUnit<'_>) {
        let slots = self.seal_with(|sealing, source| sealing.body(source, unit));
        let lifted = self.with_lift(|lift| lift.open_body(unit));
        let mut body = OpenBody {
            lift: self.lifted(lifted).flatten(),
            emission: self
                .with_emitter(|emitter, ctx, checked| emitter.open(ctx, checked, unit))
                .flatten(),
            suites: Suites::body(),
        };
        let sealed = self.take_statements(&mut body, &slots);
        self.sealed.sealing.place_body(unit, sealed);
        self.emit_body(&body, |emitter, ctx, checked, body| {
            emitter.emit(ctx, checked, body, unit);
        });
    }

    /// Take the statements emitted at `slots`, the next of `body`: their sealed
    /// nodes.
    fn take_statements(
        &mut self,
        body: &mut OpenBody,
        slots: &[CheckedStmtId],
    ) -> Vec<CheckedStmtId> {
        (slots.iter())
            .map(|slot| {
                let reach = body.suites.reach(0);
                let id = self.take_statement(body, *slot, reach);
                let tables = self.sealed.sealing.tables();
                body.suites.take(self.ctx, tables, 0, id);
                id
            })
            .collect()
    }

    /// Seal the statement emitted at `slot`, reached as `reach`, lift its
    /// closures, and declare what it nests: a compound one a part at a time,
    /// each before the node that names it.
    fn take_statement(
        &mut self,
        body: &mut OpenBody,
        slot: CheckedStmtId,
        reach: Reach,
    ) -> CheckedStmtId {
        let Some(mut open) = self.seal_with(|sealing, source| sealing.open(source, slot)) else {
            let id = self.seal_with(|sealing, source| sealing.statement(source, slot));
            self.lift_part(body, |lift, lifting| {
                lift.statement(lifting, id, reach.live)
            });
            self.declare_part(body, (DeclaredPart::Statement(id), reach));
            return id;
        };
        self.lift_part(body, |lift, lifting| {
            lift.open(lifting, open.node());
            Ok(())
        });
        let mut suites = Suites::of(self.ctx, &open.node().op, reach);
        for part in open.node().op.parts() {
            match part {
                StmtPart::Expression(slot) => {
                    let id = self
                        .seal_with(|sealing, source| sealing.expression(source, &mut open, slot));
                    self.lift_part(body, |lift, lifting| {
                        lift.expression(lifting, open.node_mut(), id, reach.live)
                    });
                    let part = DeclaredPart::Expression(open.node(), id);
                    self.declare_part(body, (part, reach));
                }
                StmtPart::Statement { id: slot, suite } => {
                    let id = self.take_statement(body, slot, suites.reach(suite));
                    suites.take(self.ctx, self.sealed.sealing.tables(), suite, id);
                    open.hold(id);
                }
            }
        }
        self.lift_part(body, |lift, lifting| {
            lift.close(lifting, open.node_mut());
            Ok(())
        });
        if let Some(emission) = &mut body.emission {
            emission.close(open.node());
        }
        self.seal_with(|sealing, _| sealing.close(open))
    }

    /// Lift one part of `body`. What the lift cannot type is the check's error.
    fn lift_part(
        &mut self,
        body: &mut OpenBody,
        lift: impl FnOnce(&mut ClosureLift<'_>, &mut BodyLift) -> Result<(), String>,
    ) {
        if let Some(lifting) = &mut body.lift {
            let lifted = self.with_lift(|closures| lift(closures, lifting));
            self.lifted(lifted);
        }
    }

    /// Declare what one part of `body` nests.
    fn declare_part(&mut self, body: &mut OpenBody, part: (DeclaredPart<'_>, Reach)) {
        if let Some(emission) = &mut body.emission {
            self.with_emitter(|emitter, ctx, checked| {
                emitter.declare(ctx, checked, emission, part);
            });
        }
    }

    /// Emit `body`, each of whose statements is taken, as `emit` does.
    fn emit_body(
        &mut self,
        body: &OpenBody,
        emit: impl FnOnce(&mut ProgramEmitter<'_>, &mut Context, CheckedBody<'_>, &OpenEmission),
    ) {
        if let Some(emission) = &body.emission {
            self.with_emitter(|emitter, ctx, checked| emit(emitter, ctx, checked, emission));
        }
    }

    /// What was lifted; the first failure is kept for the check's verdict.
    fn lifted<R>(&mut self, lifted: Result<R, String>) -> Option<R> {
        lifted
            .map_err(|error| {
                self.sealed.unlifted.get_or_insert(error);
            })
            .ok()
    }

    fn with_lift<R>(&mut self, lift: impl FnOnce(&mut ClosureLift<'_>) -> R) -> R {
        let sites = SiteTypes {
            checked_types: self.declaration_types.get_mut().settled_mut(),
            generic_parameters: self.generic_parameters.get_mut().settled_mut(),
            declaration_effects: self.declaration_effects.get_mut().settled_mut(),
        };
        lift(&mut ClosureLift::new(
            self.ctx,
            self.sealed.sealing.tables_mut(),
            sites,
        ))
    }

    fn seal_with<R>(&mut self, seal: impl FnOnce(&mut Sealing, SealSource<'_>) -> R) -> R {
        let desugars = self.statement_desugars.take().into_inner();
        self.emitter.get_mut().hold_desugars(desugars);
        let source = SealSource {
            ctx: self.ctx,
            emitted: self.emitter.get_mut().nodes(),
            signatures: Signatures {
                checked_types: self.declaration_types.get_mut().settled_mut(),
                generic_parameters: self.generic_parameters.get_mut().settled_mut(),
                declaration_effects: self.declaration_effects.get_mut().settled_mut(),
                fieldwise_conventions: &self.conformances.fieldwise_conventions,
                declaration_symbols: self.declaration_symbols.get_mut(),
            },
        };
        let sealed = seal(&mut self.sealed.sealing, source);
        let closed = self.sealed.sealing.take_closed();
        self.emitter.get_mut().close(closed);
        sealed
    }
}
