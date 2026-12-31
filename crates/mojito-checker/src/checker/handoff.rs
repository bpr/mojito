//! What the check hands on: its fact stores as the checked program's.

use super::Checker;
use super::emit::Emitter;
use mojito_checked::ast_type::AstType;
use mojito_checked::checked::{
    AnnotationSite, CheckedDefaultWrapper, CheckedProgram, CheckedTraitMember, ConformanceFacts,
    DeclarationEffect, DeclarationSites, DeclarationTables, GenericSite, OccurrenceIndex,
};
use mojito_checked::fact_store::FactMap;
use mojito_common::error::TypeError;
use mojito_common::token::SourceSpan;
use mojito_dialect::declaration::ExplicitDestroyObligation;
use pliron::context::Context;
use std::collections::HashMap;
use std::sync::Arc;

/// The checked handoff's stores: the emitted nodes with their records, the
/// check's desugars, and the four stores keyed by declaration, beside what
/// the check established with them.
#[derive(Debug)]
pub struct HandoffStores {
    desugars: HashMap<SourceSpan, super::desugar::StatementDesugar>,
    emitter: Emitter,
    checked_types: FactMap<AnnotationSite, AstType>,
    generic_parameters: FactMap<GenericSite, AstType>,
    declaration_effects: FactMap<AnnotationSite, DeclarationEffect>,
    explicit_destroy_types: HashMap<String, ExplicitDestroyObligation>,
    struct_destructors: HashMap<String, HashMap<String, bool>>,
    provided_defaults: HashMap<String, Vec<(String, usize)>>,
    struct_modules: HashMap<String, String>,
    conformances: ConformanceFacts,
    overloads: Arc<mojito_checked::package::ProgramOverloads>,
    constants: Arc<mojito_checked::package::ProgramConstants>,
    default_wrappers: Vec<CheckedDefaultWrapper>,
    trait_members: Vec<CheckedTraitMember>,
    declaration_symbols: HashMap<GenericSite, String>,
}

impl HandoffStores {
    /// The checked program: the emitted nodes, each holding its facts,
    /// with the check's desugars by node, sealed into the checked tables
    /// and declared, each body's closures lifted
    /// ([`mojito_checked::closure_uses::ClosureLift`]), beside the
    /// declaration-level tables. An occurrence the
    /// check emitted no node for is an invariant violation, the first such
    /// occurrence named.
    pub(crate) fn into_program(self, ctx: &Context) -> Result<CheckedProgram, TypeError> {
        let mut emitted = self.emitter.into_nodes();
        emitted.desugars = emitted_desugars(&emitted.index, &self.desugars);
        let mut sites = DeclarationSites {
            checked_types: self.checked_types.into_inner(),
            generic_parameters: self.generic_parameters.into_inner(),
            declaration_effects: self.declaration_effects.into_inner(),
            declaration_symbols: self.declaration_symbols,
        };
        let mut default_wrappers = self.default_wrappers;
        let mut tables = mojito_checked::emitted::seal(
            ctx,
            &emitted,
            &mut default_wrappers,
            &sites,
            &self.conformances,
        )
        .map_err(|unsealed| TypeError::InvariantViolation(unsealed.to_string()))?;
        super::held(
            mojito_checked::closure_uses::ClosureLift::new(ctx, &mut tables, &mut sites)
                .program(&default_wrappers),
        )?;
        let occurrences = OccurrenceIndex::recorded(&emitted);
        Ok(CheckedProgram::new(
            ctx,
            tables,
            sites,
            occurrences,
            DeclarationTables {
                explicit_destroy_types: self.explicit_destroy_types,
                struct_destructors: self.struct_destructors,
                provided_defaults: self.provided_defaults,
                struct_modules: self.struct_modules,
                conformances: self.conformances,
                overloads: self.overloads,
                constants: self.constants,
                default_wrappers,
                trait_members: self.trait_members,
            },
        ))
    }
}

impl Checker<'_> {
    /// Move the check's facts into the checked handoff.
    pub(crate) fn into_handoff(self) -> HandoffStores {
        debug_assert!(
            (self.lifted_expressions.borrow().keys())
                .all(|lifted| !self.emitter.borrow().holds(lifted)),
            "a body's lifted applications are recorded when its check ends"
        );
        HandoffStores {
            desugars: self.statement_desugars.take().into_inner(),
            struct_destructors: self
                .structs
                .own()
                .iter()
                .filter(|(_, info)| !info.explicit_destructors.is_empty())
                .map(|(name, info)| (name.clone(), info.explicit_destructors.clone()))
                .collect(),
            provided_defaults: self
                .structs
                .own()
                .iter()
                .filter(|(_, info)| !info.provided_defaults.is_empty())
                .map(|(name, info)| (name.clone(), info.provided_defaults.clone()))
                .collect(),
            struct_modules: self
                .structs
                .own()
                .iter()
                .map(|(name, info)| (name.clone(), info.module.clone()))
                .collect(),
            overloads: Arc::clone(&self.overload_sets),
            constants: Arc::clone(&self.program_constants),
            emitter: self.emitter.take(),
            checked_types: self.declaration_types.take(),
            generic_parameters: self.generic_parameters.take(),
            declaration_effects: self.declaration_effects.take(),
            default_wrappers: self.checked_default_wrappers(),
            trait_members: self.checked_trait_members(),
            declaration_symbols: self.declaration_symbols.take(),
            explicit_destroy_types: self.explicit_destroy_types,
            conformances: self.conformances,
        }
    }
}

/// Each of the check's `desugars` with its statements' nodes in `index`;
/// a statement no node holds keeps the slot no node holds, which the seal
/// rejects.
fn emitted_desugars(
    index: &HashMap<SourceSpan, mojito_checked::emitted::EmittedSlot>,
    desugars: &HashMap<SourceSpan, super::desugar::StatementDesugar>,
) -> HashMap<SourceSpan, mojito_checked::emitted::EmittedDesugar> {
    desugars
        .iter()
        .map(|(at, desugar)| {
            let statements = desugar
                .statements
                .iter()
                .map(|statement| match index.get(&statement.source_span()) {
                    Some(mojito_checked::emitted::EmittedSlot::Statement(id)) => *id,
                    _ => mojito_checked::checked::CheckedStmtId(u32::MAX),
                })
                .collect();
            (
                at.clone(),
                mojito_checked::emitted::EmittedDesugar {
                    statements,
                    binder: desugar.binder.clone(),
                },
            )
        })
        .collect()
}
