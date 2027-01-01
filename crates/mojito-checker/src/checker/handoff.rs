//! What the check hands on: its bodies, sealed and then emitted
//! ([`super::emission`]) as each ends, and the checked program they assemble
//! into.

use super::Checker;
use mojito_ast::ast::{Stmt, StmtKind};
use mojito_checked::checked::{
    CheckedDefaultWrapper, CheckedProgram, CheckedStmtId, CheckedStmtOp, DeclarationSites,
    DeclarationTables, OccurrenceIndex, Signatures, SiteTypes,
};
use mojito_checked::closure_uses::ClosureLift;
use mojito_checked::emitted::{EmittedNodes, SealSource, Sealing};
use mojito_checked::unit::LoweringUnit;
use mojito_common::error::TypeError;
use std::collections::HashMap;
use std::sync::Arc;

/// The bodies the check has sealed.
#[derive(Debug, Default)]
pub(super) struct SealedBodies {
    pub(super) sealing: Sealing,
    pub(super) wrappers: Vec<CheckedDefaultWrapper>,
    /// The first closure no lift could type.
    unlifted: Option<String>,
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

    /// Seal root `position`, `stmt`, whose check has ended: a function's
    /// body, or a statement that declares none.
    pub(super) fn seal_root(&mut self, position: usize, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Def { .. } => {
                if let Some(root) = self.sealed.sealing.root(position) {
                    self.seal_body(|_| Some(LoweringUnit::Function { root }));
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
                self.seal_with(|sealing, source| sealing.statement(source, position, slot));
                if matches!(stmt.kind, StmtKind::Comptime { .. })
                    && let Some(root) = self.sealed.sealing.root(position)
                {
                    self.lift(|_| Some(LoweringUnit::Constant { root }));
                    self.emit_constant(position, root);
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
        self.seal_body(|_| {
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
        });
    }

    /// Seal the body of default wrapper `index`.
    pub(super) fn seal_wrapper(&mut self, index: usize) {
        self.seal_body(|sealed| {
            let wrapper = sealed.get(index)?;
            Some(LoweringUnit::Wrapper {
                root: CheckedStmtId(0),
                wrapper,
                index,
            })
        });
    }

    /// Lift the closures of the module initializer, whose statements are all
    /// sealed.
    pub(super) fn seal_initializer(&mut self) {
        let statements = self.sealed.sealing.module_initializer();
        let lifted = self.with_lift(|lift| lift.initializer(statements.clone()));
        self.sealed.unlifted = self.sealed.unlifted.take().or_else(|| lifted.err());
        self.emit_initializer(&statements);
    }

    fn seal_body(&mut self, unit: impl Fn(&[CheckedDefaultWrapper]) -> Option<LoweringUnit<'_>>) {
        let wrappers = std::mem::take(&mut self.sealed.wrappers);
        if let Some(unit) = unit(&wrappers) {
            self.seal_with(|sealing, source| sealing.body(source, unit));
        }
        self.sealed.wrappers = wrappers;
        self.lift(&unit);
        self.emit_body(unit);
    }

    fn lift(&mut self, unit: impl Fn(&[CheckedDefaultWrapper]) -> Option<LoweringUnit<'_>>) {
        let wrappers = std::mem::take(&mut self.sealed.wrappers);
        let lifted = match unit(&wrappers) {
            Some(unit) => self.with_lift(|lift| lift.unit(unit)),
            None => Ok(()),
        };
        self.sealed.wrappers = wrappers;
        self.sealed.unlifted = self.sealed.unlifted.take().or_else(|| lifted.err());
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

    fn seal_with(&mut self, seal: impl FnOnce(&mut Sealing, SealSource<'_>)) {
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
        seal(&mut self.sealed.sealing, source);
        let closed = self.sealed.sealing.take_closed();
        self.emitter.get_mut().close(closed);
    }
}
