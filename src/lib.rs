pub use mojito_ast::{ast, call, lang_items};
pub use mojito_checked::package as checked_package;
pub use mojito_checked::unit as checked_unit;
pub use mojito_checked::{checked, declaration, declarations};
pub use mojito_checker::{checker, explicit_destroy};
pub use mojito_common::{error, literal, timing, token};
pub use mojito_comptime::comptime;
pub use mojito_dialect as dialect;
pub use mojito_emit as emit;
pub use mojito_hir::hir;
pub use mojito_lexer::lexer;

/// MIR facade: the extracted crate's surface plus the emitter's output read
/// as MIR, which cannot live in `mojito-mir` because the emitter sits above
/// it.
pub mod mir {
    pub use mojito_mir::mir::*;

    pub use crate::emission::emitted_program;

    /// Check a whole program (a top-level statement list) and emit it. See
    /// [`emitted_program`].
    pub fn lower_program(
        program: &[crate::ast::Stmt],
    ) -> Result<MirProgram, crate::error::TypeError> {
        let checked = crate::checker::check_program(program)?;
        Ok(emitted_program(&checked))
    }
}
pub use mojito_module::module;
pub use mojito_module::package as module_package;
pub use mojito_native::native;
pub use mojito_parser::parser;
pub use mojito_symbol::symbol;
pub use mojito_types::{conformance, ct, origin, param_expr, symbol_ref, types};
pub use mojito_vm::runtime;

pub mod artifact;
pub mod backend;
pub mod compiler;
pub mod emission;
pub mod locations;
pub mod package;

// Re-export commonly used types at the crate root for convenience
pub use artifact::{ArtifactRunError, run_artifact};
pub use ast::{Dtype, Expr, ImportName, ImportNames, InfixOp, Param, PrefixOp, Stmt, TypeParam};
pub use backend::{Backend, BackendKind};
pub use checked::{
    CheckedCapture, CheckedConst, CheckedExpr, CheckedNodeId, CheckedProgram, EffectFacts,
    IterationMode, IterationProtocol, ValueCategory,
};
pub use checker::{Checker, check, check_program};
pub use compiler::{
    CheckedSource, CompiledProgram, Compiler, CompilerError, Execution, ExecutionFailure,
    FinishedProgram, ImportedSource, ModuleStage, finish_elaborated, validate_module_scope,
};
pub use comptime::{ComptimeError, elaborate};
pub use ct::CtValue;
pub use error::{LexError, OwnershipError, ParseError, TypeError};
pub use lexer::Lexer;
pub use literal::{FloatLiteral, IntLiteral};
pub use module::{
    LinkOptions, ModuleError, inject_prelude, inject_prelude_with_options, link, link_source,
    link_source_with_options, link_with_options,
};
pub use origin::{
    CallableEnvironment, CaptureAccess, CaptureOrigin, CaptureOriginSet, Mutability, Origin,
    OriginParamId, OriginPlace, OriginSeg, OwnerId, RefTy,
};
pub use parser::{ParseReport, Parser};
pub use runtime::RuntimeError;
pub use token::{SourceSpan, SyntaxId, Token};
pub use types::{ParamDecl, Ty, TyArg, TyKind};

/// Lex `source` into its full token stream (a convenience for the **lex-only**
/// use of mojito as a syntax-analysis tool). Stops at the first `LexError`.
pub fn lex(source: &str) -> Result<Vec<Token>, LexError> {
    Lexer::new(source).map(|r| r.map(|(t, _)| t)).collect()
}

/// Parse `source` into the program AST (the **parse-only** front end — no type
/// checking or evaluation). Surfaces lexer errors as `ParseError::LexerError`.
pub fn parse(source: &str) -> Result<Vec<Stmt>, ParseError> {
    mojito_parser::enums::parse_module(source)
}

/// Parse for human-facing diagnostics, collecting up to `max_errors`. A report
/// with errors contains a quarantined partial AST and is not suitable for later
/// compiler stages.
#[must_use]
pub fn parse_diagnostics(source: &str, max_errors: usize) -> ParseReport {
    Parser::new(Lexer::new(source)).parse_program_diagnostic(max_errors.max(1))
}

/// Run the ownership check over a whole parsed program.
///
/// It checks and emits the program, then checks its lifetimes on the
/// dialects (`dialect::transforms::check_lifetimes::check_emitted`). It is
/// root-owned because it needs the checker.
pub fn check_ownership(program: &[ast::Stmt]) -> Result<(), error::OwnershipError> {
    let checked = checker::check_program(program)
        .map_err(|error| error::OwnershipError::InvalidInput(error.to_string()))?;
    let invalid = |errors: Vec<String>| error::OwnershipError::InvalidInput(errors.join("; "));
    let emit::Declared {
        declarations,
        invariant_errors,
    } = emit::declare_program(&checked, None);
    if !invariant_errors.is_empty() {
        return Err(invalid(invariant_errors));
    }
    let mut ctx = dialect::pliron::context::Context::new();
    let emitted = emission::emit_declared_program(&mut ctx, &checked, &declarations, &|_| None)
        .map_err(invalid)?;
    dialect::transforms::check_lifetimes::check_emitted(&mut ctx, emitted.module, &declarations)
}
