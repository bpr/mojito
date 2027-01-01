//! What the check hands on: its bodies, and the checked program they assemble
//! into.
//!
//! A body is opened before its signature is bound, taken as it is checked
//! ([`super::open_body`]), and ended where its check ends. The module
//! initializer's is set aside between its statements, since the bodies of the
//! module's declarations come between them.

use super::Checker;
use super::open_body::{OpenBody, Place};
use mojito_ast::ast::{Stmt, StmtKind};
use mojito_checked::checked::{
    CheckedDefaultWrapper, CheckedProgram, CheckedStmtId, CheckedStmtOp, DeclarationSites,
    DeclarationTables, OccurrenceIndex, Signatures, SiteTypes,
};
use mojito_checked::closure_uses::{BodyLift, ClosureLift};
use mojito_checked::emitted::{EmittedNodes, SealSource, Sealing};
use mojito_checked::steps::Reach;
use mojito_checked::unit::LoweringUnit;
use mojito_common::error::TypeError;
use mojito_emit::ProgramEmitter;
use std::collections::HashMap;
use std::sync::Arc;

/// The bodies the check has sealed.
#[derive(Default)]
pub(super) struct SealedBodies {
    pub(super) sealing: Sealing,
    pub(super) wrappers: Vec<CheckedDefaultWrapper>,
    /// The first closure no lift could type.
    unlifted: Option<String>,
    /// The body of the module initializer, unless it is the one under check.
    pub(super) initializer: Option<Box<OpenBody>>,
}

impl SealedBodies {
    /// Whether a body was not sealed whole, which the check reports.
    pub(super) const fn is_incomplete(&self) -> bool {
        self.unlifted.is_some() || self.sealing.is_incomplete()
    }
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

    /// Open the body root `position`, `stmt`, is checked into: a function's own,
    /// or the module initializer's, whose statements lie between the module's
    /// declarations.
    pub(super) fn open_root(&mut self, position: usize, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Def { .. } => {
                if let Some(root) = self.sealed.sealing.root(position) {
                    self.open_body(LoweringUnit::Function { root });
                }
            }
            StmtKind::Struct { .. } | StmtKind::Trait { .. } | StmtKind::Comptime { .. } => {}
            _ => {
                let initializer = (self.sealed.initializer.take())
                    .unwrap_or_else(|| Box::new(self.open_initializer()));
                self.open_body = Some(initializer);
            }
        }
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
            StmtKind::Comptime { .. } => {
                let slot = self.emitter.get_mut().enter_statement(stmt);
                self.seal_constant(position, slot.unwrap_or(EmittedNodes::MISSING));
            }
            _ => {
                if let Some(mut initializer) = self.open_body.take() {
                    let sealed = std::mem::take(&mut initializer.sealed);
                    self.sealed.sealing.place_root(position, sealed);
                    self.sealed.initializer = Some(initializer);
                }
            }
        }
    }

    /// Open the body of method `index` of the struct or trait `declaration`. One
    /// a body declares is taken with that body.
    pub(super) fn open_member(&mut self, module: Option<&String>, declaration: &str, index: usize) {
        if let Some(unit) = self.member_unit(module, declaration, index) {
            self.open_body(unit);
        }
    }

    /// Seal the body [`Self::open_member`] opened, whose check has ended.
    pub(super) fn seal_member(&mut self, module: Option<&String>, declaration: &str, index: usize) {
        if let Some(unit) = self.member_unit(module, declaration, index) {
            self.seal_body(unit);
        }
    }

    /// Open the body of default wrapper `index`.
    pub(super) fn open_wrapper(&mut self, index: usize) {
        self.with_wrapper(index, Self::open_body);
    }

    /// Seal the body of default wrapper `index`, whose check has ended.
    pub(super) fn seal_wrapper(&mut self, index: usize) {
        self.with_wrapper(index, Self::seal_body);
    }

    /// End the module initializer, whose statements are all taken.
    pub(super) fn seal_initializer(&mut self) {
        let initializer =
            (self.sealed.initializer.take()).unwrap_or_else(|| Box::new(self.open_initializer()));
        self.end_body(*initializer);
    }

    fn member_unit(
        &self,
        module: Option<&String>,
        declaration: &str,
        index: usize,
    ) -> Option<LoweringUnit<'static>> {
        let root = self.sealed.sealing.owner(module, declaration)?;
        let is_trait = (self.sealed.sealing.tables().statement(root))
            .is_some_and(|node| matches!(node.op, CheckedStmtOp::Trait(_)));
        Some(if is_trait {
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
        })
    }

    /// Run `take` over the lowering unit of default wrapper `index`.
    fn with_wrapper(&mut self, index: usize, take: impl FnOnce(&mut Self, LoweringUnit<'_>)) {
        let wrappers = std::mem::take(&mut self.sealed.wrappers);
        if let Some(wrapper) = wrappers.get(index) {
            let unit = LoweringUnit::Wrapper {
                root: CheckedStmtId(0),
                wrapper,
                index,
            };
            take(self, unit);
        }
        self.sealed.wrappers = wrappers;
    }

    /// Seal the module constant emitted at `slot`, root `position`, and emit
    /// what its value lifts.
    fn seal_constant(&mut self, position: usize, slot: CheckedStmtId) {
        let lift = BodyLift::initializer(self.ctx);
        let emission = self.with_emitter(|_, ctx, _| ProgramEmitter::open_constant(ctx, position));
        let mut body = OpenBody::new(Some(lift), emission, None, Place::Suite);
        let root = self.take_part(&mut body, slot, Reach::BODY);
        self.sealed.sealing.place_root(position, vec![root]);
        if let Some(emission) = &body.emission {
            self.with_emitter(|emitter, ctx, checked| {
                emitter.emit(ctx, checked, emission, LoweringUnit::Constant { root });
            });
        }
    }

    fn open_initializer(&mut self) -> OpenBody {
        let opened = self.with_emitter(|emitter, ctx, checked| {
            let emission = ProgramEmitter::open_initializer(ctx);
            let unit = emitter.start_initializer(ctx, checked, &emission, &[]);
            (emission, unit)
        });
        let (emission, unit) = opened.unzip();
        let lift = BodyLift::initializer(self.ctx);
        OpenBody::new(Some(lift), emission, unit.flatten(), Place::Suite)
    }

    /// Open the body `unit` names, whose check is about to read its signature:
    /// the declaration that holds it is sealed.
    fn open_body(&mut self, unit: LoweringUnit<'_>) {
        let lifted = self.with_lift(|lift| lift.open_body(unit));
        let lift = self.lifted(lifted).flatten();
        let opened = self.with_emitter(|emitter, ctx, checked| {
            let emission = emitter.open(ctx, checked, unit)?;
            let started = emitter.start(ctx, checked, &emission, unit);
            Some((emission, started))
        });
        let (emission, started) = opened.flatten().unzip();
        let body = OpenBody::new(lift, emission, started.flatten(), Place::Signature);
        self.open_body = Some(Box::new(body));
    }

    /// Place the statements of the body under check in the declaration that
    /// holds `unit`, which names it, and end the body.
    fn seal_body(&mut self, unit: LoweringUnit<'_>) {
        let Some(mut body) = self.open_body.take() else {
            return;
        };
        if body.place == Place::Signature {
            self.sealed.sealing.miss_body();
        }
        let sealed = std::mem::take(&mut body.sealed);
        self.sealed.sealing.place_body(unit, sealed);
        self.end_body(*body);
    }

    /// Keep the functions of `body`, each of whose statements is taken, for the
    /// module.
    fn end_body(&mut self, body: OpenBody) {
        let (Some(emission), mut unit @ Some(_)) = (body.emission, body.unit) else {
            return;
        };
        self.with_emitter(|emitter, ctx, checked| {
            if let Some(unit) = unit.take() {
                emitter.run(ctx, checked, &emission, unit);
            }
        });
        if let Some(unit) = unit {
            unit.erase(self.ctx);
        }
    }

    /// What was lifted; the first failure is kept for the check's verdict.
    pub(super) fn lifted<R>(&mut self, lifted: Result<R, String>) -> Option<R> {
        lifted
            .map_err(|error| {
                self.sealed.unlifted.get_or_insert(error);
            })
            .ok()
    }

    pub(super) fn with_lift<R>(&mut self, lift: impl FnOnce(&mut ClosureLift<'_>) -> R) -> R {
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

    pub(super) fn seal_with<R>(
        &mut self,
        seal: impl FnOnce(&mut Sealing, SealSource<'_>) -> R,
    ) -> R {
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
