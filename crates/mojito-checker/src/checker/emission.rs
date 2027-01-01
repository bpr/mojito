//! The emission of each body where its check ends, as upstream's parser emits
//! a body's ops as it reads it.

use super::Checker;
use mojito_checked::checked::{CheckedDefaultWrapper, CheckedStmtId, CheckedStmtOp};
use mojito_checked::unit::{CheckedBody, LoweringUnit, ProgramDeclarations};
use mojito_dialect::location::Locate;
use mojito_dialect::package_declarations::PackageDeclarations;
use mojito_emit::{EmittedProgram, ProgramEmitter, declare_signatures};
use pliron::context::Context;
use std::sync::Arc;

/// What a check that emits its program is lent beside its context.
#[derive(Clone, Copy)]
pub struct EmitInto<'a> {
    /// The declarations of the package the program imports, if any.
    pub package: Option<&'a Arc<PackageDeclarations>>,
    /// Where a site's span is placed.
    pub locate: Locate<'a>,
}

/// The emission of the program under check.
#[derive(Default)]
pub(super) enum Emission<'c> {
    /// The check emits nothing, or has found an error its verdict will be.
    #[default]
    None,
    /// The program's declarations are not sealed yet.
    Awaited(EmitInto<'c>),
    Open(Box<ProgramEmitter<'c>>),
    /// The signatures were not declared, in words.
    Undeclared(Vec<String>),
}

impl<'c> Checker<'c> {
    /// Emit each body of the program into the check's context, from now on.
    pub(super) fn emit_into(&mut self, into: EmitInto<'c>) {
        self.emission = Emission::Awaited(into);
    }

    /// The program's module, or why it has none, in words; `None` when the
    /// check was asked for none.
    pub(super) fn finish_emission(&mut self) -> Option<Result<EmittedProgram, Vec<String>>> {
        match std::mem::take(&mut self.emission) {
            Emission::None | Emission::Awaited(_) => None,
            Emission::Open(emitter) => Some(emitter.finish(self.ctx)),
            Emission::Undeclared(errors) => Some(Err(errors)),
        }
    }

    /// Declare the signatures of `stmts`, every declaration of which is
    /// sealed, unless the check has refused one (`refused`).
    pub(super) fn open_emission(&mut self, refused: bool) {
        let Emission::Awaited(into) = self.emission else {
            return;
        };
        if refused || self.sealed.is_incomplete() {
            self.emission = Emission::None;
            return;
        }
        let _declare = mojito_common::timing::span("declare");
        let structs = self.struct_tables();
        let roots = self.sealed.sealing.roots();
        let declarations = ProgramDeclarations {
            body: CheckedBody::new(
                self.sealed.sealing.tables(),
                self.declaration_types.get_mut(),
                self.generic_parameters.get_mut(),
                &self.overload_sets,
            ),
            roots: &roots,
            conformances: &self.conformances,
            explicit_destroy_types: &self.explicit_destroy_types,
            struct_destructors: &structs.destructors,
            provided_defaults: &structs.provided_defaults,
            struct_modules: &structs.modules,
            default_wrappers: &self.sealed.wrappers,
        };
        let opened = declare_signatures(self.ctx, declarations, into.package)
            .and_then(|signatures| ProgramEmitter::new(self.ctx, signatures, into.locate));
        self.emission = match opened {
            Ok(emitter) => Emission::Open(Box::new(emitter)),
            Err(errors) => Emission::Undeclared(errors),
        };
    }

    /// Emit the body `unit` names, whose check has ended.
    pub(super) fn emit_body(
        &mut self,
        unit: impl Fn(&[CheckedDefaultWrapper]) -> Option<LoweringUnit<'_>>,
    ) {
        let wrappers = std::mem::take(&mut self.sealed.wrappers);
        if let Some(unit) = unit(&wrappers) {
            self.with_emitter(|emitter, ctx, checked| emitter.body(ctx, checked, unit));
        }
        self.sealed.wrappers = wrappers;
    }

    /// Emit the members the compiler synthesizes for the struct `root`, or
    /// the defaults of each method the trait `root` only requires.
    pub(super) fn emit_bodiless(&mut self, root: CheckedStmtId) {
        self.with_emitter(|emitter, ctx, checked| {
            match checked.tables().statement(root).map(|node| &node.op) {
                Some(CheckedStmtOp::Struct(_)) => {
                    for unit in [
                        LoweringUnit::FieldwiseConstructor { root },
                        LoweringUnit::CopyConstructor { root },
                        LoweringUnit::MoveConstructor { root },
                        LoweringUnit::Destructor { root },
                    ] {
                        emitter.body(ctx, checked, unit);
                    }
                }
                Some(CheckedStmtOp::Trait(declaration)) => {
                    for (index, method) in declaration.methods.iter().enumerate() {
                        if method.default.is_none() {
                            let unit = LoweringUnit::TraitMember {
                                index,
                                root,
                                member: index,
                            };
                            emitter.body(ctx, checked, unit);
                        }
                    }
                }
                _ => {}
            }
        });
    }

    /// Emit what the value of the module constant `root`, the statement at
    /// `position`, lifts.
    pub(super) fn emit_constant(&mut self, position: usize, root: CheckedStmtId) {
        self.with_emitter(|emitter, ctx, checked| emitter.constant(ctx, position, checked, root));
    }

    /// Emit the module initializer, whose statements are `statements`.
    pub(super) fn emit_initializer(&mut self, statements: &[CheckedStmtId]) {
        self.with_emitter(|emitter, ctx, checked| emitter.initializer(ctx, checked, statements));
    }

    fn with_emitter(
        &mut self,
        emit: impl FnOnce(&mut ProgramEmitter<'c>, &mut Context, CheckedBody<'_>),
    ) {
        if self.sealed.is_incomplete() {
            self.emission = Emission::None;
        }
        let Emission::Open(emitter) = &mut self.emission else {
            return;
        };
        let _emit = mojito_common::timing::span("emit");
        let checked = CheckedBody::new(
            self.sealed.sealing.tables(),
            self.declaration_types.get_mut(),
            self.generic_parameters.get_mut(),
            &self.overload_sets,
        );
        emit(emitter, self.ctx, checked);
    }
}
