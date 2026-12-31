//! Stage 2: compile-time elaboration above the check.
//!
//! A pass between linking and the check that normalizes declarations, per
//! `docs/notes/comptime.md`. It evaluates nothing: the check binds every
//! parameter expression, and `native::mono` evaluates each one, running a
//! compile-time application once on the register VM
//! (`docs/notes/ctfe-request-path.md`), as upstream evaluates parameter
//! expressions only in its elaborator, after sema.
//!
//! - **Preparation** ([`prepare`]) — qualifies struct packs, synthesizes the
//!   derived `copy` and `__hash__`, parameterizes a declaration over the
//!   parameters its arguments' struct types leave unbound, and folds origin
//!   and SIMD alias bounds and `!kgen.type` parameters. It selects no arm
//!   and unrolls no loop.
//! - **Elaboration** ([`elaborate_prepared`]) — every `comptime`
//!   declaration, `comptime if`, `comptime for`, and `comptime match` is
//!   kept as written. A body's alias of an element of its own type pack
//!   (`comptime T = Ts[i]`) is spelled as that element in the statements
//!   after it, and a leading-dot `comptime` initializer is spelled at its
//!   annotated type. At module scope the parser rejects a `comptime if`
//!   or `comptime match`, and `compiler::validate_module_scope` a `comptime
//!   for`.

use mojito_ast::ast::{Expr, ExprKind, ParamArg, Stmt, StmtKind, TypeParam, WithItem};
use mojito_ast::lang_items::LangItem;

use mojito_checker::checker::InstalledInterfaces;
use mojito_common::token::Span;
use pliron::context::Context;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

/// An error from compile-time elaboration.
#[derive(Debug)]
pub enum ComptimeError {
    /// A checker diagnostic, reported verbatim: an undeclared trait a
    /// `!kgen.type` parameter is bounded by.
    Type(mojito_common::error::TypeError),
    /// A variadic struct member spelled the struct's own pack bare, where
    /// upstream requires `Self.Ts`; the message is upstream's diagnostic, the
    /// same text the checker reports for a non-pack parameter.
    UnqualifiedStructParam(String),
}

impl std::fmt::Display for ComptimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnqualifiedStructParam(name) => write!(
                f,
                "unqualified access to struct parameter '{name}'; use 'Self.{name}' instead"
            ),
            Self::Type(error) => write!(f, "{error}"),
        }
    }
}

/// Elaborate all compile-time constructs in a program, returning an ordinary AST.
///
/// The composed-stage seam: prepares the program and elaborates it, the
/// same contract the compiler driver enforces.
pub fn elaborate(program: Vec<Stmt>) -> Result<Vec<Stmt>, ComptimeError> {
    let prepared = prepare(program)?;
    elaborate_prepared(&prepared)
}

/// Prepare a linked program for source validation and elaboration.
///
/// Qualify struct packs, synthesize the derived `copy`, `__hash__`,
/// `__eq__`, `write_to`, and `write_repr_to` methods,
/// parameterize each declaration over the parameters its arguments' struct
/// types leave unbound, fold origin and SIMD alias bounds, and fold a
/// `!kgen.type`-typed parameter into a type binder. A trait
/// default stays in its trait; a conformer's wrapper for a default it
/// inherits is the check's to build, over the default's resolved signature.
///
/// These rewrites normalize declarations without selecting a `comptime if`
/// arm or unrolling a loop, so the result still carries every source body
/// the check must see.
pub fn prepare(program: Vec<Stmt>) -> Result<Vec<Stmt>, ComptimeError> {
    prepare_importing(program, None)
}

/// The declaration interfaces of the package a program imports, with the
/// compile's context, which a lookup decodes their records into.
#[derive(Clone, Copy)]
pub struct Imported<'a> {
    pub ctx: &'a Context,
    pub interfaces: &'a InstalledInterfaces,
}

/// [`prepare`] a program's own statements, `own`, beside the package it
/// imports.
///
/// `installed` holds the package's module constants as its build
/// elaborated them, whose SIMD aliases bound an own parameter. No package
/// declaration is read or rewritten.
pub fn prepare_importing(
    mut own: Vec<Stmt>,
    installed: Option<Imported<'_>>,
) -> Result<Vec<Stmt>, ComptimeError> {
    pack_qualification::qualify_struct_packs(&mut own)?;
    synthesize_copyable_copy(&mut own, installed);
    synthesize_hashable_hash(&mut own);
    synthesize_equatable_eq(&mut own);
    auto_parameterize::parameterize_unbound_arguments(&mut own, installed);
    fold_simd_alias_bounds(&mut own, installed);
    fold_kgen_type_parameters(&mut own, installed)?;
    Ok(own)
}

/// Elaborate a [`prepare`]d program.
///
/// Every `comptime` declaration, `comptime if`, `comptime for`, and
/// `comptime match` is kept as written: the check binds each parameter
/// expression, and `native::mono` evaluates it, as upstream evaluates
/// parameter expressions only in its elaborator, after sema. An importing
/// program elaborates only its own statements, as upstream's importer takes
/// a package declaration already resolved. Ordinary callers use
/// [`elaborate`]; the compiler, which prepares once, enters here.
///
/// # Errors
///
/// None today; the signature keeps the stage's seam.
pub fn elaborate_prepared(program: &[Stmt]) -> Result<Vec<Stmt>, ComptimeError> {
    let mut result = elab::block(program, None);
    for statement in &mut result {
        if let Some(source) = statement.module.clone() {
            mojito_ast::ast::stamp_source(std::slice::from_mut(statement), &source);
        }
    }
    stamp_enum_storage_writes(&mut result);
    Ok(result)
}

mod auto_parameterize;
mod elab;
mod pack_qualification;
mod params;
mod synth;

#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use params::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use synth::*;

/// A statement elaboration rebuilt from `source` with new contents. It keeps
/// the source's syntax identity: that is the occurrence-level expansion trace
/// a checked template's instances are matched by.
const fn rebuilt(source: &Stmt, kind: StmtKind) -> Stmt {
    Stmt {
        kind,
        span: source.span,
        module: None,
        syntax_id: source.syntax_id,
    }
}

/// The name an annotation applies and its bracket operands: a bare name
/// other than `Self` (no operands) or a bracket on one (`Pair[Int]`,
/// `List[]`), as the checker reads the annotation's head.
fn applied_name(annotation: &Expr) -> Option<(&str, Cow<'_, [ParamArg]>)> {
    match &annotation.kind {
        ExprKind::Identifier(name)
            if !annotation.is_self_annotation() && !annotation.is_sentinel() =>
        {
            Some((name, Cow::Borrowed(&[][..])))
        }
        _ => annotation
            .bracket_application()
            .filter(|(name, _)| *name != "Self"),
    }
}

fn mk(kind: StmtKind, span: Span) -> Stmt {
    Stmt {
        kind,
        span,
        module: None,
        syntax_id: mojito_common::token::SyntaxId::fresh(),
    }
}

/// The alias a `comptime NAME = Ts[index]` statement declares of an element
/// of a pack `is_pack` accepts, beside the expression `Ts[index]` it
/// denotes: such an alias names a parameter expression, so a template
/// carries it as that dependent element rather than evaluating it with the
/// index unknown. An enclosing struct's pack is spelled, and asked of
/// `is_pack`, as `Self.Ts`.
pub(super) fn pack_element_alias(
    kind: &StmtKind,
    is_pack: &dyn Fn(&str) -> bool,
) -> Option<(String, Expr)> {
    let StmtKind::Comptime {
        name,
        type_params,
        ty: None,
        where_clauses,
        value,
    } = kind
    else {
        return None;
    };
    let ExprKind::Index { object, index } = &value.kind else {
        return None;
    };
    if index.is_slice_literal() || !type_params.is_empty() || !where_clauses.is_empty() {
        return None;
    }
    let pack = match &object.kind {
        ExprKind::Identifier(base) => is_pack(base),
        _ => object
            .self_member()
            .is_some_and(|field| is_pack(&format!("Self.{field}"))),
    };
    pack.then(|| (name.clone(), value.clone()))
}

/// The source spelling of the MLIR type `mnemonic`,
/// `` __mlir_type.`!kgen.string` `` for `!kgen.string`, at `span`.
fn mlir_source_type(mnemonic: &str, span: mojito_common::token::Span) -> Expr {
    Expr::new(
        ExprKind::Member {
            object: Box::new(Expr::new(
                ExprKind::Identifier("__mlir_type".to_string()),
                span,
            )),
            field: mnemonic.to_string(),
        },
        span,
    )
}

mod rewrite;

#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use rewrite::*;
