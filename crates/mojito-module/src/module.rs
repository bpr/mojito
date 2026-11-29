//! Stage 1 source-module and package linking.
//!
//! Imports load `.mojo` modules or package `__init__.mojo` files, assign
//! declarations collision-free internal names, resolve qualified and selective
//! aliases, and erase module objects before the flat checked-program pipeline.
//! Imports are lexical, dependencies are deduplicated by canonical path, and
//! source provenance survives rewriting. With a compiled package, an import
//! the package's library root answers is resolved against the package's
//! module table, probing no library file.

use crate::package::{
    ModuleIdentity, ModuleRecords, PackageModule, PackageModules, PackagedModule,
};
use mojito_ast::ast::{
    ComprehensionClause, Expr, ExprKind, ImportNames, ParamArg, Stmt, StmtKind, TStringPart,
};
use mojito_ast::lang_items::{LangItem, LangItemKind, LangItemRow, LangMethod, STUBS_MODULE};
use mojito_ast::visit::{Visitor, walk_block};
use mojito_common::error::ParseError;
use mojito_common::timing;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// An error from resolving/loading modules.
#[derive(Debug)]
pub enum ModuleError {
    /// A module file could not be read.
    Io { module: String, err: std::io::Error },
    /// A module file failed to parse.
    Parse { module: String, err: ParseError },
    /// `from module import Name` where `Name` isn't a top-level declaration of it.
    NameNotFound { module: String, name: String },
    /// A second explicit import binds a local name to a different declaration.
    DuplicateImport { module: String, name: String },
    /// An import resolves to the importing module's own canonical file.
    SelfImport { module: String },
    /// An empty module path used with a form other than named sibling imports.
    EmptyModulePath,
    /// The entry module declares a name an explicit import already binds.
    Redefinition { name: String },
    /// A lookup of `name` in a loading module's imports leads back to
    /// itself.
    RecursiveReference { module: String, name: String },
    /// An installed compiler's standard-library package is missing, or is
    /// not one this compiler can read.
    InstalledPackage { path: PathBuf, reason: String },
    /// A bundled module does not declare a lang item its table row places
    /// there ([`resolve_lang_items`]).
    LangItem {
        module: String,
        name: String,
        problem: String,
    },
}

/// A link that read the modules a compiled package records from their
/// records.
#[derive(Debug)]
pub struct LinkedProgram {
    /// The linked program: the loaded modules' declarations, dependencies
    /// first, then the entry's own statements.
    pub statements: Vec<Stmt>,
    /// The position in the package's module table of each module linked
    /// from its package record, in load order.
    pub packaged: Vec<u32>,
}

/// Options for module linking.
#[derive(Debug, Clone)]
pub struct LinkOptions {
    /// Additional roots searched for absolute imports after the importing file's
    /// own directory. Each root is a directory containing module files/packages.
    pub search_roots: Vec<PathBuf>,
}

impl Default for LinkOptions {
    fn default() -> Self {
        let mut search_roots = Vec::new();
        if let Some(root) = bundled_path("stdlib") {
            search_roots.push(root);
        }
        Self { search_roots }
    }
}

impl std::fmt::Display for ModuleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io { module, err } => {
                write!(f, "cannot load module '{module}': {err}")
            }
            Self::Parse { module, err } => {
                write!(f, "in module '{module}': {err}")
            }
            Self::NameNotFound { module, name } => {
                write!(f, "module '{module}' has no declaration named '{name}'")
            }
            Self::DuplicateImport { module, name } => write!(
                f,
                "duplicate import of '{name}' from module '{module}': an earlier import already \
                 binds this name; rename one with 'as'"
            ),
            Self::SelfImport { module } => {
                write!(f, "module '{module}' imports itself")
            }
            Self::EmptyModulePath => {
                write!(
                    f,
                    "an empty relative module path requires named sibling imports"
                )
            }
            Self::Redefinition { name } => write!(
                f,
                "invalid redefinition of '{name}': an import already binds this name"
            ),
            Self::RecursiveReference { module, name } => write!(
                f,
                "attempt to resolve a recursive reference to declaration '{name}' (module \
                 '{module}')"
            ),
            Self::InstalledPackage { path, reason } => write!(
                f,
                "cannot import the standard library package '{}': {reason}",
                path.display()
            ),
            Self::LangItem {
                module,
                name,
                problem,
            } => write!(
                f,
                "the bundled module '{module}' must declare '{name}', which the compiler \
                 names: {problem}"
            ),
        }
    }
}

/// Link `entry_path` and its transitively-imported modules into one flat
/// program.
///
/// The imported declarations (dependencies first), then the entry file's own
/// statements (with its `from … import …` statements removed).
pub fn link(entry_path: &Path) -> Result<Vec<Stmt>, ModuleError> {
    link_with_options(entry_path, LinkOptions::default())
}

/// Link with explicit module search options. The entry file's directory is
/// always searched first for absolute imports; `options.search_roots` are tried
/// after that.
pub fn link_with_options(
    entry_path: &Path,
    options: LinkOptions,
) -> Result<Vec<Stmt>, ModuleError> {
    link_path(entry_path, options, None).map(|linked| linked.statements)
}

/// [`link_with_options`], linking every module `package` records from its
/// record instead of its source.
pub fn link_with_package(
    entry_path: &Path,
    options: LinkOptions,
    package: &PackageModules,
) -> Result<LinkedProgram, ModuleError> {
    link_path(entry_path, options, Some(package))
}

/// [`link_source_with_options`], linking every module `package` records
/// from its record instead of its source.
pub fn link_source_with_package(
    source: &str,
    entry_path: &Path,
    options: LinkOptions,
    package: &PackageModules,
) -> Result<LinkedProgram, ModuleError> {
    let mut linker = Linker::new(options, Some(package));
    let statements = link_source_in(&mut linker, source, entry_path)?;
    Ok(LinkedProgram {
        statements,
        packaged: linker.packaged,
    })
}

/// [`inject_prelude_with_options`], linking every module `package` records
/// from its record instead of its source.
pub fn inject_prelude_with_package(
    program: Vec<Stmt>,
    options: LinkOptions,
    package: &PackageModules,
) -> Result<LinkedProgram, ModuleError> {
    let mut linker = Linker::new(options, Some(package));
    let body = linker.resolve_entry(program, Path::new("."), None)?;
    let mut statements = std::mem::take(&mut linker.decls);
    statements.extend(body);
    Ok(LinkedProgram {
        statements,
        packaged: linker.packaged,
    })
}

/// Link `source` as [`link_source_with_options`] does, and record what
/// linking each module produced, for a package compiled from them: every
/// record beside its module's identity.
pub fn link_source_recording(
    source: &str,
    entry_path: &Path,
    options: LinkOptions,
) -> Result<(Vec<Stmt>, ModuleRecords), ModuleError> {
    let mut linker = Linker::new(options, None);
    linker.records = Some(Vec::new());
    let linked = link_source_in(&mut linker, source, entry_path)?;
    Ok((linked, linker.records.take().unwrap_or_default()))
}

fn link_path(
    entry_path: &Path,
    options: LinkOptions,
    package: Option<&PackageModules>,
) -> Result<LinkedProgram, ModuleError> {
    let _link = timing::span("link");
    let mut linker = Linker::new(options, package);
    let program = {
        let _parse = timing::span("entry.parse");
        read_and_parse(entry_path)?
    };
    let dir = entry_path.parent().unwrap_or_else(|| Path::new("."));
    let mut body = linker.resolve_entry(program, dir, Some(entry_path))?;
    let entry_module = display(entry_path);
    mojito_ast::ast::stamp_source(&mut body, &entry_module);
    let mut statements = std::mem::take(&mut linker.decls);
    statements.extend(body);
    timing::count("declarations", statements.len() as u64);
    Ok(LinkedProgram {
        statements,
        packaged: linker.packaged,
    })
}

/// Link a program that was already read from `source` at `entry_path` (so the CLI
/// doesn't read the file twice). Equivalent to [`link`] otherwise.
pub fn link_source(source: &str, entry_path: &Path) -> Result<Vec<Stmt>, ModuleError> {
    link_source_with_options(source, entry_path, LinkOptions::default())
}

/// Link an already-read source string with explicit module search options.
pub fn link_source_with_options(
    source: &str,
    entry_path: &Path,
    options: LinkOptions,
) -> Result<Vec<Stmt>, ModuleError> {
    link_source_in(&mut Linker::new(options, None), source, entry_path)
}

/// Inject the compiler-bundled implicit prelude into an already parsed program.
///
/// This is the reusable bridge for focused parse -> elaborate -> check pipelines
/// which do not have an entry file to pass through [`link`]. Ordinary production
/// compilation should continue to use `link*`, which performs the same injection
/// while also resolving imports relative to the entry path.
pub fn inject_prelude(program: Vec<Stmt>) -> Result<Vec<Stmt>, ModuleError> {
    inject_prelude_with_options(program, LinkOptions::default())
}

/// [`inject_prelude`] with explicit module search roots. Relative imports, when
/// present in the parsed program, are resolved from the current directory.
pub fn inject_prelude_with_options(
    program: Vec<Stmt>,
    options: LinkOptions,
) -> Result<Vec<Stmt>, ModuleError> {
    let mut linker = Linker::new(options, None);
    let body = linker.resolve_entry(program, Path::new("."), None)?;
    let mut result = std::mem::take(&mut linker.decls);
    result.extend(body);
    Ok(result)
}

/// The linked name of the top-level item `name` the module `module`
/// declares (`__module$std$format$tstring$__make_tstring`).
///
/// A compiler-spelled reference names a bundled item by it, as upstream's
/// `getBuiltinFunction` finds one by module path: no lookup in user scope
/// can reach or shadow it.
pub fn linked_item_name(module: &str, name: &str) -> String {
    implicit_public_identity(module, name).map_or_else(|| qualified(module, name), str::to_string)
}

/// Resolve the lang-item `rows` the module `module` declares against its
/// top-level `declarations`, as upstream's builtin lookups find each item by
/// module path and fail when the library lacks it.
///
/// Each row whose module is `module` must be declared there with its kind,
/// must link as its `linked` identity, and, for a lang item that owns lang
/// methods, must declare each method's member. The linker runs it on every
/// module it loads from source; a packaged module holds exports and no
/// declarations, and the from-source link that built its package checked it.
pub fn resolve_lang_items<'r>(
    module: &str,
    declarations: &[Stmt],
    rows: impl IntoIterator<Item = &'r LangItemRow>,
) -> Result<(), ModuleError> {
    let error = |row: &LangItemRow, problem: String| ModuleError::LangItem {
        module: row.module.to_string(),
        name: row.name.to_string(),
        problem,
    };
    for row in rows.into_iter().filter(|row| row.module == module) {
        let declared = declarations
            .iter()
            .filter(|stmt| declared_name(stmt) == Some(row.name))
            .find(|stmt| declares_kind(stmt, row.kind))
            .ok_or_else(|| error(row, format!("no top-level {:?} declares it", row.kind)))?;
        let linked = linked_item_name(module, row.name);
        if linked != row.linked {
            return Err(error(
                row,
                format!("it links as '{linked}', not '{}'", row.linked),
            ));
        }
        let StmtKind::Struct { methods, .. } = &declared.kind else {
            continue;
        };
        if let Some(missing) = LangItem::find(row.module, row.name)
            .into_iter()
            .flat_map(LangMethod::of)
            .find(|method| !methods.iter().any(|m| m.name == method.member()))
        {
            return Err(error(
                row,
                format!("it declares no method '{}'", missing.member()),
            ));
        }
    }
    Ok(())
}

/// The linked name of the entry module's top-level item `name`, for an item
/// whose bare name a loaded module also links.
pub fn entry_item_name(name: &str) -> String {
    qualified(ENTRY_MODULE, name)
}

/// The dotted path of the module that declares the item linked as `linked`.
///
/// It is the trailing segments of the stamped `source`'s path under whose
/// dotted name the module links the item as `linked` (`std.collections.list`
/// for `List`, `pkg.shapes` for `__module$pkg$shapes$Sq`), else the
/// source's file stem, which qualifies an entry module's items.
pub fn declaring_module_path(linked: &str, source: Option<&str>) -> String {
    let Some(source) = source else {
        return ENTRY_MODULE.to_string();
    };
    let source = source.split('$').next().unwrap_or(source);
    let mut segments: Vec<String> = Path::new(source)
        .with_extension("")
        .components()
        .filter_map(|component| match component {
            std::path::Component::Normal(segment) => Some(segment.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if segments.last().is_some_and(|last| last == "__init__") {
        segments.pop();
    }
    let declared = linked
        .strip_prefix("__module$")
        .map_or(linked, |rest| rest.rsplit('$').next().unwrap_or(rest));
    (1..=segments.len())
        .map(|count| segments[segments.len() - count..].join("."))
        .find(|module| linked_item_name(module, declared) == linked)
        .or_else(|| segments.last().cloned())
        .unwrap_or_else(|| ENTRY_MODULE.to_string())
}

fn rewrite_expr(
    expr: &mut Expr,
    names: &HashMap<String, String>,
    namespaces: &HashMap<String, HashMap<String, String>>,
) {
    match &mut expr.kind {
        ExprKind::Identifier(name) => rename(name, names),
        ExprKind::Call {
            name,
            param_args,
            args,
            kwargs,
        } => {
            rename(name, names);
            rewrite_args(param_args, names, namespaces);
            for arg in args {
                rewrite_expr(arg, names, namespaces);
            }
            for arg in kwargs {
                rewrite_expr(&mut arg.value, names, namespaces);
            }
        }
        ExprKind::MethodCall {
            object,
            method,
            args,
            kwargs,
        } => {
            if let Some(target) = namespace_member(object, method, namespaces) {
                for arg in args.iter_mut() {
                    rewrite_expr(arg, names, namespaces);
                }
                for arg in kwargs.iter_mut() {
                    rewrite_expr(&mut arg.value, names, namespaces);
                }
                expr.kind = ExprKind::Call {
                    name: target,
                    param_args: Vec::new(),
                    args: std::mem::take(args),
                    kwargs: std::mem::take(kwargs),
                };
            } else {
                rewrite_expr(object, names, namespaces);
                for arg in args {
                    rewrite_expr(arg, names, namespaces);
                }
                for arg in kwargs {
                    rewrite_expr(&mut arg.value, names, namespaces);
                }
            }
        }
        ExprKind::Member { object, field } => {
            if let Some(target) = namespace_member(object, field, namespaces) {
                expr.kind = ExprKind::Identifier(target);
            } else {
                rewrite_expr(object, names, namespaces);
            }
        }
        ExprKind::Invoke {
            callee,
            param_args,
            args,
            kwargs,
        } => {
            rewrite_expr(callee, names, namespaces);
            rewrite_args(param_args, names, namespaces);
            for arg in args {
                rewrite_expr(arg, names, namespaces);
            }
            for arg in kwargs {
                rewrite_expr(&mut arg.value, names, namespaces);
            }
        }
        ExprKind::Prefix(_, value) | ExprKind::Transfer(value) => {
            rewrite_expr(value, names, namespaces);
        }
        ExprKind::Infix(_, left, right)
        | ExprKind::Index {
            object: left,
            index: right,
        } => {
            rewrite_expr(left, names, namespaces);
            rewrite_expr(right, names, namespaces);
        }
        ExprKind::ListLit(values) | ExprKind::TupleLit(values) => {
            for value in values {
                rewrite_expr(value, names, namespaces);
            }
        }
        ExprKind::InitializerList { args, kwargs } => {
            for arg in args {
                rewrite_expr(arg, names, namespaces);
            }
            for arg in kwargs {
                rewrite_expr(&mut arg.value, names, namespaces);
            }
        }
        ExprKind::BraceLit(entries) => {
            for (key, value) in entries {
                rewrite_expr(key, names, namespaces);
                if let Some(value) = value {
                    rewrite_expr(value, names, namespaces);
                }
            }
        }
        ExprKind::Named { value, .. } => rewrite_expr(value, names, namespaces),
        ExprKind::IfExpr {
            cond,
            then_branch,
            else_branch,
        } => {
            rewrite_expr(cond, names, namespaces);
            rewrite_expr(then_branch, names, namespaces);
            rewrite_expr(else_branch, names, namespaces);
        }
        ExprKind::Compare { first, rest } => {
            rewrite_expr(first, names, namespaces);
            for (_, value) in rest {
                rewrite_expr(value, names, namespaces);
            }
        }
        ExprKind::Slice {
            object,
            lower,
            upper,
            step,
            ..
        } => {
            rewrite_expr(object, names, namespaces);
            for value in [lower, upper, step].into_iter().flatten() {
                rewrite_expr(value, names, namespaces);
            }
        }
        ExprKind::MultiIndex { object, args } => {
            rewrite_expr(object, names, namespaces);
            for argument in args {
                match argument {
                    mojito_ast::ast::SubscriptArg::Index(value)
                    | mojito_ast::ast::SubscriptArg::Keyword { value, .. } => {
                        rewrite_expr(value, names, namespaces);
                    }
                    mojito_ast::ast::SubscriptArg::Slice {
                        lower, upper, step, ..
                    }
                    | mojito_ast::ast::SubscriptArg::KeywordSlice {
                        lower, upper, step, ..
                    } => {
                        for value in [lower, upper, step].into_iter().flatten() {
                            rewrite_expr(value, names, namespaces);
                        }
                    }
                }
            }
        }
        ExprKind::TString { parts, .. } => {
            for part in parts {
                if let TStringPart::Expr(value) = part {
                    rewrite_expr(value, names, namespaces);
                }
            }
        }
        ExprKind::FunctionType(callable) => {
            for parameter in &mut callable.type_params {
                rewrite_type_param(parameter, names, namespaces);
            }
            for param in &mut callable.params {
                rewrite_expr(&mut param.ty, names, namespaces);
                if let Some(origin) = &mut param.origin {
                    for expr in origin {
                        rewrite_expr(expr, names, namespaces);
                    }
                }
            }
            rewrite_expr(&mut callable.ret, names, namespaces);
            for origin in callable.ret_reference.iter_mut().flatten() {
                rewrite_expr(origin, names, namespaces);
            }
            if let Some(error) = &mut callable.raises_type {
                rewrite_expr(error, names, namespaces);
            }
            for clause in &mut callable.where_clauses {
                rewrite_expr(clause, names, namespaces);
            }
        }
        ExprKind::GeneratorType { params, result } => {
            for parameter in params {
                rewrite_type_param(parameter, names, namespaces);
            }
            rewrite_expr(result, names, namespaces);
        }
        ExprKind::Comprehension {
            key,
            value,
            clauses,
            ..
        } => {
            for clause in clauses {
                match clause {
                    ComprehensionClause::For { iter, .. } => {
                        rewrite_expr(iter, names, namespaces);
                    }
                    ComprehensionClause::If(condition) => {
                        rewrite_expr(condition, names, namespaces);
                    }
                }
            }
            if let Some(key) = key {
                rewrite_expr(key, names, namespaces);
            }
            rewrite_expr(value, names, namespaces);
        }
        _ => {}
    }
}

fn rewrite_program(
    body: &mut [Stmt],
    names: &HashMap<String, String>,
    namespaces: &HashMap<String, HashMap<String, String>>,
) {
    for stmt in body {
        rewrite_stmt(stmt, names, namespaces);
    }
}

fn rename(name: &mut String, names: &HashMap<String, String>) {
    if let Some(replacement) = names.get(name) {
        *name = replacement.clone();
    }
}

fn collect_bound_names<'a>(body: &'a [Stmt], names: &mut HashSet<&'a str>) {
    for statement in body {
        match &statement.kind {
            StmtKind::VarDecl { name, .. }
            | StmtKind::RefDecl { name, .. }
            | StmtKind::Def { name, .. }
            | StmtKind::Struct { name, .. }
            | StmtKind::Trait { name, .. }
            | StmtKind::Comptime { name, .. } => {
                names.insert(name);
            }
            StmtKind::For { target, body, .. } => {
                names.extend(target.declared_names());
                collect_bound_names(body, names);
            }
            StmtKind::ComptimeFor { var, body, .. } => {
                names.insert(var);
                collect_bound_names(body, names);
            }
            StmtKind::Destructure { target, .. } => {
                names.extend(target.declared_names());
            }
            StmtKind::Match { cases, .. } | StmtKind::ComptimeMatch { cases, .. } => {
                for case in cases {
                    names.extend(case.pattern.bindings().into_iter().map(|(name, _)| name));
                    collect_bound_names(&case.body, names);
                }
            }
            StmtKind::If { branches, orelse } | StmtKind::ComptimeIf { branches, orelse } => {
                for (condition, block) in branches {
                    if let Some(pattern) = condition.pattern() {
                        names.extend(pattern.bindings().into_iter().map(|(name, _)| name));
                    }
                    collect_bound_names(block, names);
                }
                if let Some(block) = orelse {
                    collect_bound_names(block, names);
                }
            }
            StmtKind::While { cond, body, .. } => {
                if let Some(pattern) = cond.pattern() {
                    names.extend(pattern.bindings().into_iter().map(|(name, _)| name));
                }
                collect_bound_names(body, names);
            }
            StmtKind::With { body, .. } => {
                collect_bound_names(body, names);
            }
            StmtKind::Try {
                body,
                except,
                orelse,
                finalbody,
            } => {
                collect_bound_names(body, names);
                if let Some((binding, block)) = except {
                    if let Some(binding) = binding {
                        names.insert(binding);
                    }
                    collect_bound_names(block, names);
                }
                if let Some(block) = orelse {
                    collect_bound_names(block, names);
                }
                if let Some(block) = finalbody {
                    collect_bound_names(block, names);
                }
            }
            _ => {}
        }
    }
}

fn remove_bound_names(body: &[Stmt], names: &mut HashMap<String, String>) {
    for statement in body {
        match &statement.kind {
            StmtKind::VarDecl { name, .. }
            | StmtKind::RefDecl { name, .. }
            | StmtKind::Def { name, .. }
            | StmtKind::Struct { name, .. }
            | StmtKind::Trait { name, .. } => {
                names.remove(name);
            }
            StmtKind::For { target, body, .. } => {
                for name in target.declared_names() {
                    names.remove(name);
                }
                remove_bound_names(body, names);
            }
            StmtKind::ComptimeFor { var, body, .. } => {
                names.remove(var);
                remove_bound_names(body, names);
            }
            StmtKind::Destructure { target, .. } => {
                for name in target.declared_names() {
                    names.remove(name);
                }
            }
            StmtKind::Match { cases, .. } | StmtKind::ComptimeMatch { cases, .. } => {
                for case in cases {
                    for (name, _) in case.pattern.bindings() {
                        names.remove(name);
                    }
                    remove_bound_names(&case.body, names);
                }
            }
            StmtKind::If { branches, orelse } | StmtKind::ComptimeIf { branches, orelse } => {
                for (condition, block) in branches {
                    for (name, _) in condition
                        .pattern()
                        .map(|p| p.bindings())
                        .unwrap_or_default()
                    {
                        names.remove(name);
                    }
                    remove_bound_names(block, names);
                }
                if let Some(block) = orelse {
                    remove_bound_names(block, names);
                }
            }
            StmtKind::While { cond, body, .. } => {
                for (name, _) in cond.pattern().map(|p| p.bindings()).unwrap_or_default() {
                    names.remove(name);
                }
                remove_bound_names(body, names);
            }
            StmtKind::With { body, .. } => {
                remove_bound_names(body, names);
            }
            StmtKind::Try {
                body,
                except,
                orelse,
                finalbody,
            } => {
                remove_bound_names(body, names);
                if let Some((binding, block)) = except {
                    if let Some(binding) = binding {
                        names.remove(binding);
                    }
                    remove_bound_names(block, names);
                }
                if let Some(block) = orelse {
                    remove_bound_names(block, names);
                }
                if let Some(block) = finalbody {
                    remove_bound_names(block, names);
                }
            }
            _ => {}
        }
    }
}

/// Builtin names exported by the canonical `std.traits`/`std.origin` module
/// homes. These traits and the origin spellings `std.origin` does not
/// declare are compiler builtins with no source declaration, so the module
/// files export them through this table (mirroring the audited upstream
/// export surface). The table is additive, so
/// a module with real declarations keeps them. Matched by canonical-path
/// suffix, wherever the library is installed.
fn builtin_module_exports(canon: &Path) -> Option<&'static [&'static str]> {
    let normalized = canon.to_string_lossy().replace('\\', "/");
    BUILTIN_MODULE_EXPORTS
        .iter()
        .find(|(suffix, _)| normalized.ends_with(suffix))
        .map(|(_, names)| *names)
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Refuse `imported` when it is the module whose canonical path is
/// `importer`.
fn check_self_import(
    importer: Option<&Path>,
    imported: &ResolvedModule,
) -> Result<(), ModuleError> {
    if importer == Some(imported.key.as_path()) {
        Err(ModuleError::SelfImport {
            module: imported.asked.clone(),
        })
    } else {
        Ok(())
    }
}

fn program_uses_kwargs(program: &[Stmt]) -> bool {
    program.iter().any(|stmt| match &stmt.kind {
        StmtKind::Def { params, body, .. } => {
            params
                .iter()
                .any(|p| p.kind == mojito_ast::ast::ParamKind::KwVariadic)
                || program_uses_kwargs(body)
        }
        StmtKind::Struct { methods, .. } => methods.iter().any(|method| {
            method
                .params
                .iter()
                .any(|p| p.kind == mojito_ast::ast::ParamKind::KwVariadic)
                || program_uses_kwargs(&method.body)
        }),
        StmtKind::Trait { methods, .. } => methods.iter().any(|method| {
            method
                .params
                .iter()
                .any(|p| p.kind == mojito_ast::ast::ParamKind::KwVariadic)
                || method
                    .default_body
                    .as_deref()
                    .is_some_and(program_uses_kwargs)
        }),
        StmtKind::If { branches, orelse } => {
            branches.iter().any(|(_, body)| program_uses_kwargs(body))
                || orelse
                    .as_ref()
                    .is_some_and(|body| program_uses_kwargs(body))
        }
        StmtKind::Match { cases, .. } | StmtKind::ComptimeMatch { cases, .. } => {
            cases.iter().any(|case| program_uses_kwargs(&case.body))
        }
        StmtKind::While { body, .. }
        | StmtKind::For { body, .. }
        | StmtKind::ComptimeFor { body, .. } => program_uses_kwargs(body),
        _ => false,
    })
}

fn link_source_in(
    linker: &mut Linker<'_>,
    source: &str,
    entry_path: &Path,
) -> Result<Vec<Stmt>, ModuleError> {
    let _link = timing::span("link");
    let program = {
        let _parse = timing::span("entry.parse");
        parse(source).map_err(|err| ModuleError::Parse {
            module: display(entry_path),
            err,
        })?
    };
    let dir = entry_path.parent().unwrap_or_else(|| Path::new("."));
    let mut body = linker.resolve_entry(program, dir, Some(entry_path))?;
    let entry_module = display(entry_path);
    mojito_ast::ast::stamp_source(&mut body, &entry_module);
    let mut result = std::mem::take(&mut linker.decls);
    result.extend(body);
    timing::count("declarations", result.len() as u64);
    Ok(result)
}

fn display(path: &Path) -> String {
    path.display().to_string()
}

struct Linker<'p> {
    options: LinkOptions,
    /// The compiled package whose modules link from their records.
    package: Option<&'p PackageModules>,
    /// The search roots' canonical paths, in order, computed when a module
    /// found on the filesystem is first named.
    canonical_roots: std::cell::OnceCell<Vec<PathBuf>>,
    /// While recording, the dotted names of the loads each module being
    /// loaded asks for, innermost last.
    loads: Vec<Vec<String>>,
    /// While recording, each loaded module's record, beside its identity.
    records: Option<ModuleRecords>,
    /// Module files already entered (canonical path) — dedup + cycle break.
    loaded: HashSet<PathBuf>,
    /// The top-level declaration names each loaded module exposes (for validating
    /// `from module import Name`).
    exports: HashMap<PathBuf, HashMap<String, String>>,
    /// Namespace-valued imports exposed by each module. Keys are relative
    /// qualified paths (`sub`, `sub.nested`) and values are the declarations
    /// visible through that namespace. This is what lets a package initializer
    /// deliberately re-export a submodule without making every file below the
    /// package directory an implicit member.
    namespace_exports: HashMap<PathBuf, HashMap<String, HashMap<String, String>>>,
    /// Each loading module's top-level imports, by the name each binds: a
    /// cycle peer's lookup that misses its provisional exports resolves
    /// one on demand, as upstream resolves an import declaration when a
    /// name is looked up.
    pending: HashMap<PathBuf, PendingImports>,
    /// Hoisted declarations from all loaded modules, in dependency order.
    decls: Vec<Stmt>,
    /// The table position of each module loaded from its package record,
    /// in order.
    packaged: Vec<u32>,
    /// Stable public bindings exported by the fully loaded implicit prelude.
    /// `None` while the prelude and its own dependency graph are bootstrapping.
    prelude_bindings: Option<HashMap<String, String>>,
}

/// An import's module, resolved once: every later step reads its identity
/// rather than consulting the filesystem again.
struct ResolvedModule {
    /// Its source file, as its declarations' locations name it.
    path: PathBuf,
    /// Its source file's canonical path, its identity in the link.
    key: PathBuf,
    /// Its dotted name, which its linked names spell.
    name: String,
    /// The dotted path the import spelled, which diagnostics name.
    asked: String,
}

impl ResolvedModule {
    /// The package module `entry`, recorded under `name`.
    fn packaged(name: &str, entry: &PackagedModule) -> Self {
        Self {
            path: entry.path.clone(),
            key: entry.canonical.clone(),
            name: name.to_string(),
            asked: name.to_string(),
        }
    }
}

/// A loading module's top-level imports, unresolved.
struct PendingImports {
    /// The module's directory, which its relative imports start from.
    dir: PathBuf,
    /// `from X import Y [as Z]`, by the name it binds.
    named: HashMap<String, PendingName>,
    /// `from X import *`, in source order: each source's level and path.
    wildcards: Vec<(usize, Vec<String>)>,
    /// `from . import a [as b]`, by the name it binds: the level and the
    /// package member, or else submodule, it names.
    submodules: HashMap<String, (usize, String)>,
}

impl PendingImports {
    fn new(dir: &Path, program: &[Stmt]) -> Self {
        let mut pending = Self {
            dir: dir.to_path_buf(),
            named: HashMap::new(),
            wildcards: Vec::new(),
            submodules: HashMap::new(),
        };
        for stmt in program {
            let StmtKind::FromImport { level, path, names } = &stmt.kind else {
                continue;
            };
            match names {
                ImportNames::Wildcard => pending.wildcards.push((*level, path.clone())),
                ImportNames::Names(items) => {
                    for item in items {
                        let local = item.alias.clone().unwrap_or_else(|| item.name.clone());
                        if path.is_empty() {
                            pending
                                .submodules
                                .insert(local, (*level, item.name.clone()));
                        } else {
                            pending.named.insert(
                                local,
                                PendingName {
                                    level: *level,
                                    path: path.clone(),
                                    name: item.name.clone(),
                                },
                            );
                        }
                    }
                }
            }
        }
        pending
    }
}

/// One pending `from X import Y`: `X`'s level and path, and `Y`.
#[derive(Clone)]
struct PendingName {
    level: usize,
    path: Vec<String>,
    name: String,
}

struct ImportScope<'a> {
    bindings: &'a mut HashMap<String, String>,
    namespaces: &'a mut HashMap<String, HashMap<String, String>>,
    explicit_imports: &'a mut HashSet<String>,
}

impl<'p> Linker<'p> {
    fn new(mut options: LinkOptions, package: Option<&'p PackageModules>) -> Self {
        // Explicit LinkOptions replace `Default`, but the compiler-bundled
        // prelude must remain resolvable. Keep user roots ahead of the bundled
        // fallback so their ordinary import-resolution order is unchanged.
        if let Some(root) = bundled_path("stdlib")
            && !options.search_roots.contains(&root)
        {
            options.search_roots.push(root);
        }
        Self {
            options,
            package,
            canonical_roots: std::cell::OnceCell::new(),
            loads: Vec::new(),
            records: None,
            loaded: HashSet::new(),
            exports: HashMap::new(),
            namespace_exports: HashMap::new(),
            pending: HashMap::new(),
            decls: Vec::new(),
            packaged: Vec::new(),
            prelude_bindings: None,
        }
    }

    fn ensure_prelude(&mut self) -> Result<(), ModuleError> {
        if self.prelude_bindings.is_some() {
            return Ok(());
        }
        let _prelude = timing::span("prelude.load");
        let Some(prelude) = self.bundled_module(PRELUDE_MODULE) else {
            // `CARGO_MANIFEST_DIR` is present for normal Cargo builds. Keeping
            // this branch permits parse-only consumers on unusual build systems.
            self.prelude_bindings = Some(HashMap::new());
            return Ok(());
        };
        // The compiler-called stubs (a sequence pattern's length test, a
        // `comptime for`'s iterator steps) are known by module path, as
        // upstream's `getBuiltinFunction` finds them: linked with the
        // prelude, every module may reach them. The prelude links its own
        // dependencies first, so the stubs' imports (`std.os.os`'s
        // `_abort_base`) load in the prelude's order.
        self.load_module(&prelude)?;
        if let Some(stubs) = self.bundled_module(STUBS_MODULE) {
            self.load_module(&stubs)?;
        }
        let exports = self
            .exports
            .get(&prelude.key)
            .expect("a loaded prelude records its exports");
        let mut bindings = HashMap::with_capacity(PRELUDE_EXPORTS.len());
        for &name in PRELUDE_EXPORTS {
            let target = exports.get(name).ok_or_else(|| ModuleError::NameNotFound {
                module: PRELUDE_MODULE.to_string(),
                name: name.to_string(),
            })?;
            bindings.insert(name.to_string(), target.clone());
        }
        self.prelude_bindings = Some(bindings);
        Ok(())
    }

    /// Resolve the entry program's imports (loading their modules) and return its
    /// own non-import statements (declarations + top-level code + `main`).
    fn resolve_entry(
        &mut self,
        program: Vec<Stmt>,
        dir: &Path,
        importer: Option<&Path>,
    ) -> Result<Vec<Stmt>, ModuleError> {
        let _resolve = timing::span("entry.resolve");
        self.ensure_prelude()?;
        let importer = importer.map(canonical);
        let importer = importer.as_deref();
        let mut bindings = self.prelude_bindings.clone().unwrap_or_default();
        let mut namespaces = HashMap::new();
        let mut loading = Vec::new();
        let mut explicit_imports = HashSet::new();
        if program_uses_kwargs(&program) {
            self.bind_kwargs_runtime(&mut bindings)?;
        }
        let mut body = Vec::new();
        for stmt in program {
            match &stmt.kind {
                StmtKind::FromImport { level, path, names } => {
                    self.apply_from_import(
                        dir,
                        importer,
                        *level,
                        path,
                        names,
                        ImportScope {
                            bindings: &mut bindings,
                            namespaces: &mut namespaces,
                            explicit_imports: &mut explicit_imports,
                        },
                    )?;
                }
                StmtKind::Import { path, alias } => {
                    self.apply_import(
                        dir,
                        importer,
                        path,
                        alias.as_deref(),
                        &mut namespaces,
                        &mut loading,
                    )?;
                }
                _ => body.push(stmt),
            }
        }
        // The entry module's own top-level declarations shadow implicit prelude
        // names throughout the module, as `load_module` lets an imported
        // module's locals do; an explicitly imported name cannot be declared
        // again.
        for name in body.iter().filter_map(declared_name) {
            if explicit_imports.contains(name) {
                return Err(ModuleError::Redefinition {
                    name: name.to_string(),
                });
            }
            bindings.remove(name);
        }
        self.resolve_namespace_members(&body, &loading, &mut namespaces)?;
        self.resolve_scoped_imports(&mut body, dir, importer, &bindings, &namespaces)?;
        // A declaration lives in its module's namespace: one whose name a
        // loaded module links bare, a compiler builtin identity, or a
        // prelude name takes the entry module's qualified name, so it never
        // meets the library's, whatever spelling the compiler knows it by.
        let bare: HashSet<&str> = self
            .exports
            .values()
            .flat_map(HashMap::values)
            .map(String::as_str)
            .filter(|target| !target.starts_with("__module$"))
            .chain(
                BUILTIN_MODULE_EXPORTS
                    .iter()
                    .flat_map(|(_, names)| names.iter().copied()),
            )
            .chain(PRELUDE_EXPORTS.iter().copied())
            .collect();
        let own: HashMap<String, String> = body
            .iter()
            .filter_map(declared_name)
            .filter(|name| *name != "main" && bare.contains(name))
            .map(|name| (name.to_string(), entry_item_name(name)))
            .collect();
        if !own.is_empty() {
            rewrite_program(&mut body, &own, &HashMap::new());
        }
        Ok(body)
    }

    /// Load the kwargs runtime and bind its `StringDict`, for a module that
    /// declares a `**kwargs` parameter.
    fn bind_kwargs_runtime(
        &mut self,
        bindings: &mut HashMap<String, String>,
    ) -> Result<(), ModuleError> {
        let item = LangItem::StringDict;
        let Some(runtime) = self.bundled_module(item.module()) else {
            return Ok(());
        };
        self.load_module(&runtime)?;
        if let Some(target) = self.exports[&runtime.key].get(item.name()) {
            bindings.insert(item.name().to_string(), target.clone());
        }
        Ok(())
    }

    /// Load a module file (once): resolve its own imports first, then hoist its
    /// top-level declarations (excluding `main`).
    fn load_module(&mut self, module: &ResolvedModule) -> Result<(), ModuleError> {
        if let Some(loads) = self.loads.last_mut() {
            loads.push(module.name.clone());
        }
        if !self.loaded.insert(module.key.clone()) {
            // A completed module has its final exports; a mutual-cycle peer has
            // the provisional local exports published below.
            return Ok(());
        }
        let (path, canon, module_name) = (&module.path, &module.key, module.name.as_str());
        if let Some((position, record)) = self
            .package
            .and_then(|package| package.module(module_name, canon))
        {
            return self.load_packaged(module, position, record);
        }
        if self.records.is_some() {
            self.loads.push(Vec::new());
        }
        let program = read_and_parse_named(path, module_name)?;
        resolve_lang_items(
            module_name,
            &program,
            LangItem::ALL.iter().map(|item| item.row()),
        )?;
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        let mut local = HashMap::new();
        for stmt in &program {
            if let Some(name) = declared_name(stmt) {
                if name == "main" {
                    continue;
                }
                local.insert(name.to_string(), linked_item_name(module_name, name));
            }
        }
        // Publish local declarations before following imports so a distinct
        // module in a mutual cycle can bind them while this module is loading.
        self.exports.insert(canon.clone(), local.clone());
        self.pending
            .insert(canon.clone(), PendingImports::new(dir, &program));
        let importer = Some(canon.as_path());
        // Modules loaded after prelude bootstrap see the same implicit names as
        // the entry module. Prelude dependencies themselves are loaded while the
        // table is `None` and therefore use only their explicit imports.
        let implicit_bindings = self.prelude_bindings.clone().unwrap_or_default();
        let mut bindings = implicit_bindings.clone();
        let mut namespaces = HashMap::new();
        let mut loading = Vec::new();
        let mut explicit_exports = HashSet::new();
        let mut explicit_imports = HashSet::new();
        if module_name != LangItem::StringDict.module() && program_uses_kwargs(&program) {
            self.bind_kwargs_runtime(&mut bindings)?;
        }
        for stmt in &program {
            match &stmt.kind {
                StmtKind::FromImport {
                    level,
                    path: mpath,
                    names,
                } => {
                    self.apply_from_import(
                        dir,
                        importer,
                        *level,
                        mpath,
                        names,
                        ImportScope {
                            bindings: &mut bindings,
                            namespaces: &mut namespaces,
                            explicit_imports: &mut explicit_imports,
                        },
                    )?;
                    if let ImportNames::Names(items) = names {
                        explicit_exports.extend(
                            items.iter().map(|item| {
                                item.alias.clone().unwrap_or_else(|| item.name.clone())
                            }),
                        );
                    }
                }
                StmtKind::Import { path: mpath, alias } => {
                    self.apply_import(
                        dir,
                        importer,
                        mpath,
                        alias.as_deref(),
                        &mut namespaces,
                        &mut loading,
                    )?;
                }
                _ => {}
            }
        }
        bindings.extend(local.clone());
        let mut declarations: Vec<_> = program
            .into_iter()
            .filter(|stmt| declared_name(stmt).is_some_and(|name| name != "main"))
            .collect();
        self.resolve_namespace_members(&declarations, &loading, &mut namespaces)?;
        self.resolve_scoped_imports(&mut declarations, dir, importer, &bindings, &namespaces)?;
        rewrite_program(&mut declarations, &bindings, &namespaces);
        mojito_ast::ast::stamp_source(&mut declarations, &display(path));
        self.decls.extend(declarations);
        let mut exports = local;
        for (name, target) in bindings {
            // Implicit prelude visibility is not an implicit re-export from every
            // user module. A source-level named import is different: facades such
            // as `from std.collections.list import List` deliberately re-export
            // that binding even though the same public identity is also implicit.
            // The prelude module itself is built before this table is populated,
            // so its deliberate imports remain public exports as well. A
            // leading underscore does not hide a named import, as at the pin
            // (`std.sys` re-exports `_RegisterPackType`); only a wildcard
            // import skips such names.
            if !exports.contains_key(&name)
                && (!implicit_bindings.contains_key(&name) || explicit_exports.contains(&name))
            {
                exports.insert(name, target);
            }
        }
        // A canonical module home (`std.traits`, `std.reflection`, …) exports
        // compiler builtins that have no source declaration. Bind them as
        // identities: the checker resolves these names structurally.
        if let Some(builtin_names) = builtin_module_exports(canon) {
            for name in builtin_names {
                exports
                    .entry((*name).to_string())
                    .or_insert_with(|| (*name).to_string());
            }
        }
        let visible_namespaces: HashMap<_, _> = namespaces
            .into_iter()
            .filter(|(name, _)| !name.split('.').next().is_some_and(|p| p.starts_with('_')))
            .collect();
        if self.records.is_some()
            && let Some(loads) = self.loads.pop()
        {
            let record = PackageModule {
                loads,
                exports: exports.clone().into_iter().collect(),
                namespaces: visible_namespaces
                    .iter()
                    .map(|(name, exports)| (name.clone(), exports.clone().into_iter().collect()))
                    .collect(),
            };
            let identity = ModuleIdentity {
                name: module_name.to_string(),
                canonical: canon.to_string_lossy().into_owned(),
                path: display(path),
            };
            if let Some(records) = &mut self.records {
                records.push((identity, record));
            }
        }
        self.pending.remove(canon);
        self.exports.insert(canon.clone(), exports);
        self.namespace_exports
            .insert(canon.clone(), visible_namespaces);
        Ok(())
    }

    /// Load `module` from its package `record`, at `position` in the
    /// package's module table: what linking it from source would produce,
    /// with no source read. Each load the record replays is found in the
    /// table by its dotted name.
    fn load_packaged(
        &mut self,
        module: &ResolvedModule,
        position: u32,
        record: PackageModule,
    ) -> Result<(), ModuleError> {
        // The module's final exports are published before its loads, as
        // its local ones are when it links from source, so a mutual-cycle
        // peer can bind them.
        self.exports
            .insert(module.key.clone(), record.exports.into_iter().collect());
        for name in &record.loads {
            let load = self
                .package
                .and_then(|package| package.entry(name))
                .map(|entry| ResolvedModule::packaged(name, entry))
                .ok_or_else(|| ModuleError::Io {
                    module: name.clone(),
                    err: std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        "the package records no such module",
                    ),
                })?;
            self.load_module(&load)?;
        }
        self.packaged.push(position);
        self.namespace_exports.insert(
            module.key.clone(),
            record
                .namespaces
                .into_iter()
                .map(|(name, exports)| (name, exports.into_iter().collect()))
                .collect(),
        );
        Ok(())
    }

    /// Bind an ordinary `import a.b.c` namespace. Current Mojo binds every
    /// prefix for an unaliased dotted import; an aliased import binds only the
    /// alias. Prefixes which are ordinary directories are still valid namespace
    /// objects even when they do not contain an `__init__.mojo` file. Each
    /// namespace bound to a module still loading goes to `loading` beside
    /// that module's key, for [`Self::resolve_namespace_members`].
    fn apply_import(
        &mut self,
        dir: &Path,
        importer: Option<&Path>,
        path: &[String],
        alias: Option<&str>,
        namespaces: &mut HashMap<String, HashMap<String, String>>,
        loading: &mut Vec<(String, PathBuf)>,
    ) -> Result<(), ModuleError> {
        let module = self.resolve_module(dir, 0, path)?;
        check_self_import(importer, &module)?;
        self.load_module(&module)?;
        let mut bind =
            |linker: &Self,
             key: &Path,
             local: String,
             namespaces: &mut HashMap<String, HashMap<String, String>>| {
                linker.bind_namespace_tree(key, &local, namespaces);
                if linker.pending.contains_key(key) {
                    loading.push((local, key.to_path_buf()));
                }
            };
        if let Some(alias) = alias {
            bind(self, &module.key, alias.to_string(), namespaces);
            return Ok(());
        }

        for end in 1..path.len() {
            let prefix = &path[..end];
            if let Some(prefix_module) = self.find_module(dir, prefix) {
                self.load_module(&prefix_module)?;
                bind(self, &prefix_module.key, prefix.join("."), namespaces);
            } else {
                namespaces.entry(prefix.join(".")).or_default();
            }
        }
        bind(self, &module.key, path.join("."), namespaces);
        Ok(())
    }

    /// Resolve on demand each member `body` reads through a namespace in
    /// `loading`, bound to a module whose imports are still pending, and
    /// bind that namespace again with it, as upstream resolves an import
    /// declaration when a qualified name is looked up.
    fn resolve_namespace_members(
        &mut self,
        body: &[Stmt],
        loading: &[(String, PathBuf)],
        namespaces: &mut HashMap<String, HashMap<String, String>>,
    ) -> Result<(), ModuleError> {
        if loading.is_empty() {
            return Ok(());
        }
        let mut uses = NamespaceUses::default();
        walk_block(&mut uses, body);
        uses.0.sort();
        uses.0.dedup();
        for (namespace, member) in uses.0 {
            let Some((_, key)) = loading.iter().find(|(local, _)| *local == namespace) else {
                continue;
            };
            if namespaces
                .get(&namespace)
                .is_some_and(|exports| !exports.contains_key(&member))
                && self.resolve_pending(key, &member, &mut Vec::new())?
            {
                self.bind_namespace_tree(key, &namespace, namespaces);
            }
        }
        Ok(())
    }

    fn bind_namespace_tree(
        &self,
        canon: &Path,
        local: &str,
        namespaces: &mut HashMap<String, HashMap<String, String>>,
    ) {
        namespaces.insert(local.to_string(), self.exports[canon].clone());
        if let Some(children) = self.namespace_exports.get(canon) {
            for (suffix, exports) in children {
                namespaces.insert(format!("{local}.{suffix}"), exports.clone());
            }
        }
    }

    #[allow(
        clippy::needless_pass_by_value,
        reason = "borrow bundle: its own fields are `&mut`"
    )]
    fn bind_from_imports(
        &self,
        module: &ResolvedModule,
        names: &ImportNames,
        scope: ImportScope<'_>,
    ) -> Result<(), ModuleError> {
        let exports = &self.exports[&module.key];
        let namespace_exports = self.namespace_exports.get(&module.key);
        match names {
            ImportNames::Wildcard => {
                scope.bindings.extend(
                    exports
                        .iter()
                        .filter(|(n, _)| !n.starts_with('_'))
                        .map(|(n, t)| (n.clone(), t.clone())),
                );
                if let Some(children) = namespace_exports {
                    for (name, child_exports) in children {
                        if !name.split('.').next().is_some_and(|p| p.starts_with('_')) {
                            scope.namespaces.insert(name.clone(), child_exports.clone());
                        }
                    }
                }
            }
            ImportNames::Names(items) => {
                for item in items {
                    let local = item.alias.clone().unwrap_or_else(|| item.name.clone());
                    if let Some(target) = exports.get(&item.name) {
                        if scope.explicit_imports.contains(&local)
                            && scope
                                .bindings
                                .get(&local)
                                .is_some_and(|previous| previous != target)
                        {
                            return Err(ModuleError::DuplicateImport {
                                module: module.asked.clone(),
                                name: local,
                            });
                        }
                        scope.bindings.insert(local.clone(), target.clone());
                        scope.explicit_imports.insert(local);
                    } else if let Some(children) = namespace_exports
                        && let Some(child_exports) = children.get(&item.name)
                    {
                        scope
                            .namespaces
                            .insert(local.clone(), child_exports.clone());
                        let prefix = format!("{}.", item.name);
                        for (name, exports) in children {
                            if let Some(suffix) = name.strip_prefix(&prefix) {
                                scope
                                    .namespaces
                                    .insert(format!("{local}.{suffix}"), exports.clone());
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn apply_from_import(
        &mut self,
        dir: &Path,
        importer: Option<&Path>,
        level: usize,
        path: &[String],
        names: &ImportNames,
        scope: ImportScope<'_>,
    ) -> Result<(), ModuleError> {
        if path.is_empty() {
            let ImportNames::Names(items) = names else {
                return Err(ModuleError::EmptyModulePath);
            };
            for item in items {
                if let Some(package) = self.relative_package(dir, level, importer)
                    && self.package_member(&package, &item.name, &mut Vec::new())?
                {
                    self.bind_from_imports(
                        &package,
                        &ImportNames::Names(vec![item.clone()]),
                        ImportScope {
                            bindings: &mut *scope.bindings,
                            namespaces: &mut *scope.namespaces,
                            explicit_imports: &mut *scope.explicit_imports,
                        },
                    )?;
                    continue;
                }
                let submodule = vec![item.name.clone()];
                let module = self.resolve_module(dir, level, &submodule)?;
                check_self_import(importer, &module)?;
                self.load_module(&module)?;
                self.bind_namespace_tree(
                    &module.key,
                    &item.alias.clone().unwrap_or_else(|| item.name.clone()),
                    scope.namespaces,
                );
            }
            return Ok(());
        }
        let module = self.resolve_module(dir, level, path)?;
        check_self_import(importer, &module)?;
        self.load_module(&module)?;
        match names {
            ImportNames::Names(items) => {
                for item in items {
                    self.resolve_pending(&module.key, &item.name, &mut Vec::new())?;
                }
            }
            ImportNames::Wildcard => self.force_pending(&module.key)?,
        }
        self.check_names(&module, names)?;
        self.bind_from_imports(&module, names, scope)
    }

    /// Publish `name` from the loading module `key` by resolving the
    /// pending import that binds it, loading its source first; `true` once
    /// `key` exports it. A completed module has no pending imports.
    /// `visiting` holds the lookups under way, and meeting one again is
    /// the pin's recursive-reference error.
    fn resolve_pending(
        &mut self,
        key: &Path,
        name: &str,
        visiting: &mut Vec<(PathBuf, String)>,
    ) -> Result<bool, ModuleError> {
        if self.exports.get(key).is_some_and(|e| e.contains_key(name)) {
            return Ok(true);
        }
        let Some(pending) = self.pending.get(key) else {
            return Ok(false);
        };
        let dir = pending.dir.clone();
        let named = pending.named.get(name).cloned();
        let wildcards = pending.wildcards.clone();
        let submodule = pending.submodules.get(name).cloned();
        // A wildcard skips a private name, and a prelude name, which every
        // module sees implicitly rather than as its export.
        let wildcard = !name.starts_with('_')
            && !self
                .prelude_bindings
                .as_ref()
                .is_some_and(|bindings| bindings.contains_key(name));
        if named.is_none() && submodule.is_none() && (!wildcard || wildcards.is_empty()) {
            return Ok(false);
        }
        let lookup = (key.to_path_buf(), name.to_string());
        if visiting.contains(&lookup) {
            return Err(ModuleError::RecursiveReference {
                module: self.rooted_module_name(key).unwrap_or_else(|| display(key)),
                name: name.to_string(),
            });
        }
        visiting.push(lookup);
        let found = if let Some(entry) = named {
            self.publish_pending(key, name, &dir, &entry, visiting)?
        } else if let Some((level, submodule)) = submodule {
            self.publish_relative(key, name, &dir, level, &submodule, visiting)?
        } else {
            let mut found = false;
            for (level, path) in wildcards {
                let source = PendingName {
                    level,
                    path,
                    name: name.to_string(),
                };
                if self.publish_pending(key, name, &dir, &source, visiting)? {
                    found = true;
                    break;
                }
            }
            found
        };
        visiting.pop();
        Ok(found)
    }

    /// Resolve every pending import of the loading module `key`, for a
    /// wildcard import of it. A name that only leads back to itself is
    /// left out, as nothing names it.
    fn force_pending(&mut self, key: &Path) -> Result<(), ModuleError> {
        let Some(pending) = self.pending.get(key) else {
            return Ok(());
        };
        let mut names: Vec<String> = pending
            .named
            .keys()
            .chain(pending.submodules.keys())
            .cloned()
            .collect();
        let dir = pending.dir.clone();
        for (level, path) in pending.wildcards.clone() {
            let module = self.resolve_module(&dir, level, &path)?;
            self.load_module(&module)?;
            if self.pending.contains_key(&module.key) {
                self.force_pending(&module.key)?;
            }
            names.extend(
                self.exports[&module.key]
                    .keys()
                    .filter(|name| !name.starts_with('_'))
                    .cloned(),
            );
        }
        names.sort();
        names.dedup();
        for name in names {
            match self.resolve_pending(key, &name, &mut Vec::new()) {
                Ok(_) | Err(ModuleError::RecursiveReference { .. }) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    /// Load the module `source` imports from, relative to `dir`, and once
    /// it exports `source.name`, publish that declaration from `key` as
    /// `name`.
    fn publish_pending(
        &mut self,
        key: &Path,
        name: &str,
        dir: &Path,
        source: &PendingName,
        visiting: &mut Vec<(PathBuf, String)>,
    ) -> Result<bool, ModuleError> {
        let module = self.resolve_module(dir, source.level, &source.path)?;
        self.load_module(&module)?;
        if !self.resolve_pending(&module.key, &source.name, visiting)? {
            return Ok(false);
        }
        let target = self.exports[&module.key][&source.name].clone();
        self.exports
            .entry(key.to_path_buf())
            .or_default()
            .insert(name.to_string(), target);
        Ok(true)
    }

    /// Publish `name` from the loading module `key`, which binds it by
    /// `from <level dots> import member`: the package's member when its
    /// `__init__` has one, as upstream looks the name up in the package
    /// before its submodule, else the submodule `member` as a namespace.
    fn publish_relative(
        &mut self,
        key: &Path,
        name: &str,
        dir: &Path,
        level: usize,
        member: &str,
        visiting: &mut Vec<(PathBuf, String)>,
    ) -> Result<bool, ModuleError> {
        if let Some(package) = self.relative_package(dir, level, Some(key))
            && self.package_member(&package, member, visiting)?
        {
            if let Some(target) = self.exports[&package.key].get(member).cloned() {
                self.exports
                    .entry(key.to_path_buf())
                    .or_default()
                    .insert(name.to_string(), target);
            } else {
                let mut children = HashMap::new();
                for (path, exports) in &self.namespace_exports[&package.key] {
                    if let Some(suffix) = path.strip_prefix(member)
                        && (suffix.is_empty() || suffix.starts_with('.'))
                    {
                        children.insert(format!("{name}{suffix}"), exports.clone());
                    }
                }
                self.namespace_exports
                    .entry(key.to_path_buf())
                    .or_default()
                    .extend(children);
            }
            return Ok(true);
        }
        let module = self.resolve_module(dir, level, &[member.to_string()])?;
        self.load_module(&module)?;
        let mut children = HashMap::new();
        self.bind_namespace_tree(&module.key, name, &mut children);
        self.namespace_exports
            .entry(key.to_path_buf())
            .or_default()
            .extend(children);
        Ok(true)
    }

    /// The package `level` dots above `dir`, its `__init__.mojo`, unless it
    /// has none or is `importer` itself, whose own names a `from .` import
    /// does not reach.
    fn relative_package(
        &self,
        dir: &Path,
        level: usize,
        importer: Option<&Path>,
    ) -> Option<ResolvedModule> {
        let mut base = dir.to_path_buf();
        for _ in 1..level {
            base.pop();
        }
        let init = base.join("__init__.mojo");
        if !init.exists() {
            return None;
        }
        let package = self.filesystem_module(init, &[".".repeat(level)]);
        (importer != Some(package.key.as_path())).then_some(package)
    }

    /// Load `package` and resolve its member `name`; `true` once it
    /// exports `name` as a declaration or a namespace.
    fn package_member(
        &mut self,
        package: &ResolvedModule,
        name: &str,
        visiting: &mut Vec<(PathBuf, String)>,
    ) -> Result<bool, ModuleError> {
        self.load_module(package)?;
        self.resolve_pending(&package.key, name, visiting)?;
        Ok(self.exports[&package.key].contains_key(name)
            || self
                .namespace_exports
                .get(&package.key)
                .is_some_and(|children| children.contains_key(name)))
    }

    fn resolve_scoped_imports(
        &mut self,
        body: &mut Vec<Stmt>,
        dir: &Path,
        importer: Option<&Path>,
        inherited_bindings: &HashMap<String, String>,
        inherited_namespaces: &HashMap<String, HashMap<String, String>>,
    ) -> Result<(), ModuleError> {
        let mut bindings = inherited_bindings.clone();
        let mut namespaces = inherited_namespaces.clone();
        let mut loading = Vec::new();
        let mut explicit_imports = HashSet::new();
        let mut resolved = Vec::with_capacity(body.len());
        for mut statement in std::mem::take(body) {
            match &statement.kind {
                StmtKind::FromImport { level, path, names } => {
                    self.apply_from_import(
                        dir,
                        importer,
                        *level,
                        path,
                        names,
                        ImportScope {
                            bindings: &mut bindings,
                            namespaces: &mut namespaces,
                            explicit_imports: &mut explicit_imports,
                        },
                    )?;
                }
                StmtKind::Import { path, alias } => {
                    self.apply_import(
                        dir,
                        importer,
                        path,
                        alias.as_deref(),
                        &mut namespaces,
                        &mut loading,
                    )?;
                }
                _ => {
                    self.resolve_namespace_members(
                        std::slice::from_ref(&statement),
                        &loading,
                        &mut namespaces,
                    )?;
                    self.resolve_imports_in_statement(
                        &mut statement,
                        dir,
                        importer,
                        &bindings,
                        &namespaces,
                    )?;
                    rewrite_stmt(&mut statement, &bindings, &namespaces);
                    if let Some(local) = lexical_binding_name(&statement) {
                        bindings.remove(local);
                        explicit_imports.remove(local);
                        remove_namespace_binding(&mut namespaces, local);
                    }
                    resolved.push(statement);
                }
            }
        }
        *body = resolved;
        Ok(())
    }

    fn resolve_imports_in_statement(
        &mut self,
        statement: &mut Stmt,
        dir: &Path,
        importer: Option<&Path>,
        bindings: &HashMap<String, String>,
        namespaces: &HashMap<String, HashMap<String, String>>,
    ) -> Result<(), ModuleError> {
        match &mut statement.kind {
            StmtKind::Def {
                type_params,
                params,
                body,
                ..
            } => {
                let (bindings, namespaces) =
                    &without_parameter_names(bindings, namespaces, type_params);
                let local_bindings = without_local_bindings(
                    bindings,
                    params.iter().map(|param| param.name.clone()),
                    body,
                );
                let local_namespaces = without_local_namespaces(
                    namespaces,
                    params.iter().map(|param| param.name.clone()),
                    body,
                );
                self.resolve_scoped_imports(
                    body,
                    dir,
                    importer,
                    &local_bindings,
                    &local_namespaces,
                )?;
            }
            StmtKind::Struct {
                type_params,
                methods,
                ..
            } => {
                let (bindings, namespaces) =
                    &without_parameter_names(bindings, namespaces, type_params);
                for method in methods {
                    let (bindings, namespaces) =
                        &without_parameter_names(bindings, namespaces, &method.type_params);
                    let local_bindings = without_local_bindings(
                        bindings,
                        method.params.iter().map(|param| param.name.clone()),
                        &method.body,
                    );
                    let local_namespaces = without_local_namespaces(
                        namespaces,
                        method.params.iter().map(|param| param.name.clone()),
                        &method.body,
                    );
                    self.resolve_scoped_imports(
                        &mut method.body,
                        dir,
                        importer,
                        &local_bindings,
                        &local_namespaces,
                    )?;
                }
            }
            StmtKind::Trait { methods, .. } => {
                for method in methods {
                    if let Some(body) = &mut method.default_body {
                        self.resolve_scoped_imports(body, dir, importer, bindings, namespaces)?;
                    }
                }
            }
            StmtKind::If { branches, orelse } | StmtKind::ComptimeIf { branches, orelse } => {
                for (_, block) in branches {
                    self.resolve_scoped_imports(block, dir, importer, bindings, namespaces)?;
                }
                if let Some(block) = orelse {
                    self.resolve_scoped_imports(block, dir, importer, bindings, namespaces)?;
                }
            }
            StmtKind::Match { cases, .. } | StmtKind::ComptimeMatch { cases, .. } => {
                for case in cases {
                    self.resolve_scoped_imports(
                        &mut case.body,
                        dir,
                        importer,
                        bindings,
                        namespaces,
                    )?;
                }
            }
            StmtKind::While { body, .. }
            | StmtKind::For { body, .. }
            | StmtKind::ComptimeFor { body, .. }
            | StmtKind::With { body, .. } => {
                self.resolve_scoped_imports(body, dir, importer, bindings, namespaces)?;
            }
            StmtKind::Try {
                body,
                except,
                orelse,
                finalbody,
            } => {
                self.resolve_scoped_imports(body, dir, importer, bindings, namespaces)?;
                if let Some((_, block)) = except {
                    self.resolve_scoped_imports(block, dir, importer, bindings, namespaces)?;
                }
                if let Some(block) = orelse {
                    self.resolve_scoped_imports(block, dir, importer, bindings, namespaces)?;
                }
                if let Some(block) = finalbody {
                    self.resolve_scoped_imports(block, dir, importer, bindings, namespaces)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Verify each `from module import Name` names a declaration the module exposes
    /// (a wildcard `*` is unconditional).
    fn check_names(
        &self,
        module: &ResolvedModule,
        names: &mojito_ast::ast::ImportNames,
    ) -> Result<(), ModuleError> {
        let exports = self.exports.get(&module.key);
        if let mojito_ast::ast::ImportNames::Names(list) = names {
            for item in list {
                let known = exports.is_some_and(|e| e.contains_key(&item.name))
                    || self
                        .namespace_exports
                        .get(&module.key)
                        .is_some_and(|e| e.contains_key(&item.name));
                if !known {
                    return Err(ModuleError::NameNotFound {
                        module: module.asked.clone(),
                        name: item.name.clone(),
                    });
                }
            }
        }
        Ok(())
    }

    /// The dotted module path of the file `canon` under the first search
    /// root holding it (`std/io/file.mojo` is `std.io.file`, a package's
    /// `__init__.mojo` its directory), or `None` outside every root.
    fn rooted_module_name(&self, canon: &Path) -> Option<String> {
        let relative = self
            .canonical_roots
            .get_or_init(|| {
                self.options
                    .search_roots
                    .iter()
                    .map(|root| canonical(root))
                    .collect()
            })
            .iter()
            .find_map(|root| canon.strip_prefix(root).ok())?;
        let mut parts: Vec<String> = relative
            .components()
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .collect();
        let file = parts.pop()?;
        if file != "__init__.mojo" {
            parts.push(file.strip_suffix(".mojo")?.to_string());
        }
        (!parts.is_empty()).then(|| parts.join("."))
    }

    /// Resolve an import's module. `level` is the leading-dot count (0 =
    /// absolute: the importing file's directory, then each search root, or
    /// the bundled root alone for `std`; 1 =
    /// same package, i.e. `from_dir`; each extra level climbs one
    /// directory). An absolute module found nowhere resolves to its missing
    /// file beside the importer, whose load reports it.
    fn resolve_module(
        &self,
        from_dir: &Path,
        level: usize,
        path: &[String],
    ) -> Result<ResolvedModule, ModuleError> {
        if path.is_empty() {
            return Err(ModuleError::EmptyModulePath);
        }
        if level > 0 {
            let mut base = from_dir.to_path_buf();
            for _ in 1..level {
                base.pop();
            }
            return Ok(self.filesystem_module(module_path_under(base, path), path));
        }
        Ok(self.find_module(from_dir, path).unwrap_or_else(|| {
            let base = path
                .first()
                .filter(|first| *first == STD_PACKAGE)
                .and_then(|_| bundled_path("stdlib"))
                .unwrap_or_else(|| from_dir.to_path_buf());
            self.filesystem_module(module_path_under(base, path), path)
        }))
    }

    /// The absolute module `path` in the importing file's directory
    /// `from_dir`, else under the first search root holding it. The
    /// bundled library's `std` is found only at the bundled root, as
    /// upstream's toolchain always reads `std` from the package it ships:
    /// no directory or search root can replace it.
    fn find_module(&self, from_dir: &Path, path: &[String]) -> Option<ResolvedModule> {
        if path.first().is_some_and(|first| first == STD_PACKAGE) {
            return self.find_at_root(&bundled_path("stdlib")?, path);
        }
        let local = module_path_under(from_dir.to_path_buf(), path);
        if local.exists() {
            return Some(self.filesystem_module(local, path));
        }
        self.options
            .search_roots
            .iter()
            .find_map(|root| self.find_at_root(root, path))
    }

    /// The module `path` under the search root `root`. The compiled
    /// package's library root is answered by the package's module table,
    /// as upstream's importer finds a module in a package, probing no file;
    /// any other root is probed.
    fn find_at_root(&self, root: &Path, path: &[String]) -> Option<ResolvedModule> {
        if let Some(package) = self.package.filter(|package| package.root() == root) {
            let name = path.join(".");
            return package
                .entry(&name)
                .map(|entry| ResolvedModule::packaged(&name, entry));
        }
        let candidate = module_path_under(root.to_path_buf(), path);
        candidate
            .exists()
            .then(|| self.filesystem_module(candidate, path))
    }

    /// The bundled library's module `name` (`std.prelude`), if the library
    /// has it.
    fn bundled_module(&self, name: &str) -> Option<ResolvedModule> {
        let root = bundled_path("stdlib")?;
        let path: Vec<String> = name.split('.').map(str::to_string).collect();
        self.find_at_root(&root, &path)
    }

    /// The module file at `path`, imported as `asked`.
    fn filesystem_module(&self, path: PathBuf, asked: &[String]) -> ResolvedModule {
        let key = canonical(&path);
        let asked = asked.join(".");
        // A module under a search root is named by its path there, as Mojo
        // names a symbol by its module path, whichever import first reached
        // it: `from .file import FileHandle` inside `std/io` loads
        // `std.io.file`.
        let name = self
            .rooted_module_name(&key)
            .unwrap_or_else(|| asked.clone());
        ResolvedModule {
            path,
            key,
            name,
            asked,
        }
    }
}

/// Rewrites a type parameter's expressions. A lone value type that is a
/// module-qualified name (`T: m.Greet`) the namespace resolves to a
/// declaration's identity is that name, as `from m import Greet` spells it,
/// and the check classifies the bound by what it names.
fn rewrite_type_param(
    parameter: &mut mojito_ast::ast::TypeParam,
    names: &HashMap<String, String>,
    namespaces: &HashMap<String, HashMap<String, String>>,
) {
    for bound in &mut parameter.bounds {
        rewrite_expr(bound, names, namespaces);
    }
    if let Some(ty) = &mut parameter.value_type {
        rewrite_expr(ty, names, namespaces);
        if matches!(ty.kind, ExprKind::Identifier(_)) {
            parameter.bounds = parameter.value_type.take().into_iter().collect();
        }
    }
    if let Some(ty) = &mut parameter.callable_bound {
        rewrite_expr(ty, names, namespaces);
    }
    if let Some(value) = &mut parameter.origin_mutability {
        rewrite_expr(value, names, namespaces);
    }
    if let Some(value) = &mut parameter.default {
        rewrite_expr(value, names, namespaces);
    }
}

fn rewrite_args(
    args: &mut [ParamArg],
    names: &HashMap<String, String>,
    namespaces: &HashMap<String, HashMap<String, String>>,
) {
    for arg in args {
        match arg {
            ParamArg::Value(expr) => rewrite_expr(expr, names, namespaces),
            ParamArg::Named { value, .. } => {
                rewrite_args(std::slice::from_mut(value), names, namespaces);
            }
        }
    }
}

fn qualified(module: &str, name: &str) -> String {
    format!(
        "__module${}${name}",
        module.replace(|c: char| !c.is_ascii_alphanumeric(), "$")
    )
}

/// Each imported module path's exports, by the name it binds.
type Namespaces = HashMap<String, HashMap<String, String>>;

/// The import renames and namespaces visible under a declaration's
/// compile-time parameters: each parameter name shadows an imported name
/// across the declaration's signature and body, as a run-time parameter
/// does in its body.
fn without_parameter_names<'a>(
    names: &'a HashMap<String, String>,
    namespaces: &'a Namespaces,
    type_params: &[mojito_ast::ast::TypeParam],
) -> (Cow<'a, HashMap<String, String>>, Cow<'a, Namespaces>) {
    let parameters = || {
        type_params
            .iter()
            .map(|parameter| parameter.name.trim_start_matches('*').to_string())
    };
    let shadows = parameters().any(|name| {
        names.contains_key(&name)
            || namespaces
                .keys()
                .any(|path| path == &name || path.starts_with(&format!("{name}.")))
    });
    if shadows {
        (
            Cow::Owned(without_local_bindings(names, parameters(), &[])),
            Cow::Owned(without_local_namespaces(namespaces, parameters(), &[])),
        )
    } else {
        (Cow::Borrowed(names), Cow::Borrowed(namespaces))
    }
}

fn without_local_bindings(
    names: &HashMap<String, String>,
    params: impl IntoIterator<Item = String>,
    body: &[Stmt],
) -> HashMap<String, String> {
    let mut visible = names.clone();
    for name in params {
        visible.remove(&name);
    }
    remove_bound_names(body, &mut visible);
    visible
}

fn without_local_namespaces(
    namespaces: &HashMap<String, HashMap<String, String>>,
    params: impl IntoIterator<Item = String>,
    body: &[Stmt],
) -> HashMap<String, HashMap<String, String>> {
    let mut visible = namespaces.clone();
    for name in params {
        remove_namespace_binding(&mut visible, &name);
    }
    let mut bound = HashSet::new();
    collect_bound_names(body, &mut bound);
    for name in &bound {
        remove_namespace_binding(&mut visible, name);
    }
    visible
}

fn remove_namespace_binding(
    namespaces: &mut HashMap<String, HashMap<String, String>>,
    local: &str,
) {
    namespaces.retain(|name, _| name != local && !name.starts_with(&format!("{local}.")));
}

fn module_path_under(mut base: PathBuf, path: &[String]) -> PathBuf {
    for part in path {
        base.push(part);
    }
    let package = base.join("__init__.mojo");
    if package.exists() {
        package
    } else {
        base.with_extension("mojo")
    }
}

/// Each canonical module home's builtin exports, by path suffix
/// ([`builtin_module_exports`]).
const BUILTIN_MODULE_EXPORTS: &[(&str, &[&str])] = &[
    (
        "std/traits.mojo",
        &[
            "AnyType",
            "Movable",
            "IsTriviallyMovable",
            "Copyable",
            "ImplicitlyCopyable",
            "IsTriviallyCopyable",
            "Deinitable",
            "IsTriviallyDeinitable",
        ],
    ),
    ("std/reflection/reflect.mojo", &["reflect"]),
    ("std/reflection/type_info.mojo", &["_unqualified_type_name"]),
    ("std/ffi/__init__.mojo", &["external_call"]),
];

/// The module name the entry file's colliding declarations are qualified by.
const ENTRY_MODULE: &str = "__main__";

/// The bundled library's top-level package.
const STD_PACKAGE: &str = "std";

const PRELUDE_MODULE: &str = "std.prelude";

const PRELUDE_EXPORTS: &[&str] = &[
    "Array",
    "List",
    "Set",
    "Dict",
    "Optional",
    "OptionalReg",
    "Tuple",
    "ParameterList",
    "TypeList",
    "VariadicList",
    "VariadicPack",
    "Sized",
    "SizedRaising",
    "len",
    "Equatable",
    "Comparable",
    "Bool",
    "Boolable",
    "any",
    "all",
    "Floatable",
    "FloatableRaising",
    "Identifiable",
    "Defaultable",
    "RegisterPassable",
    "TrivialRegisterPassable",
    "Indexer",
    "index",
    "Intable",
    "IntableRaising",
    "SIMDLength",
    "DType",
    "Error",
    "NoneType",
    "SIMD",
    "Scalar",
    "Int",
    "Int8",
    "UInt8",
    "Int16",
    "UInt16",
    "Int32",
    "UInt32",
    "Int64",
    "UInt64",
    "Float16",
    "Float32",
    "Float64",
    "Byte",
    "UInt",
    "BFloat16",
    "Float4_e2m1fn",
    "Float8_e4m3fn",
    "Float8_e4m3fnuz",
    "Float8_e5m2",
    "Float8_e5m2fnuz",
    "Float8_e8m0fnu",
    "Int128",
    "Int256",
    "UInt128",
    "UInt256",
    "StringLiteral",
    "IntLiteral",
    "FloatLiteral",
    "Origin",
    "ImmOrigin",
    "MutOrigin",
    "AnyOrigin",
    "ImmutAnyOrigin",
    "MutAnyOrigin",
    "OriginSet",
    "ImmStaticOrigin",
    "UntrackedOrigin",
    "ImmUntrackedOrigin",
    "MutUntrackedOrigin",
    "UnsafeAnyOrigin",
    "MutUnsafeAnyOrigin",
    "ImmUnsafeAnyOrigin",
    "debug_assert",
    "Absable",
    "Roundable",
    "abs",
    "divmod",
    "max",
    "min",
    "pow",
    "round",
    "Hashable",
    "EnumLike",
    "SumType",
    "UnionLike",
    "range",
    "Slice",
    "slice",
    "String",
    "StringSpan",
    "StringSlice",
    "StaticString",
    "Codepoint",
    "TString",
    "Writable",
    "Writer",
    "repr",
    "alloc",
    "AddressSpace",
    "Pointer",
    "MutPointer",
    "ImmPointer",
    "OptionalPointer",
    "OptionalMutPointer",
    "OptionalImmPointer",
    "OpaquePointer",
    "MutOpaquePointer",
    "ImmOpaquePointer",
    "hash",
    "atol",
    "atof",
    "iter",
    "map",
    "next",
    "rebind_var",
    "Iterable",
    "IterableOwned",
    "Iterator",
    "StopIteration",
    "reversed",
    "open",
    "FileHandle",
    "RawFileDescriptor",
];

fn bundled_path(relative: &str) -> Option<PathBuf> {
    bundled_root().map(|root| root.join(relative))
}

/// The root holding the compiler's bundled support files (the directory
/// containing `stdlib/`).
///
/// The installation's `share/mojito/` when the running executable is
/// installed ([`installed_prefix`]), else the development source tree.
///
/// Resolved once per process.
pub fn bundled_root() -> Option<PathBuf> {
    static ROOT: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    // In a development tree the prelude is the existence probe: a root
    // without it cannot serve the bundled stdlib, whatever directories it
    // has.
    ROOT.get_or_init(|| {
        if let Some(prefix) = installed_prefix() {
            return Some(installed_share(&prefix));
        }
        if let Some(manifest) = option_env!("CARGO_MANIFEST_DIR") {
            // This crate lives at `crates/mojito-module/`, so the development
            // tree's `stdlib/` sits two levels above its manifest; probe the
            // manifest dir too in case the crate is ever vendored flat.
            let manifest = PathBuf::from(manifest);
            for root in [manifest.clone(), manifest.join("../..")] {
                if root.join(PRELUDE_PATH).is_file() {
                    return Some(root);
                }
            }
        }
        None
    })
    .clone()
}

/// The installation prefix of the running executable: `<exe>/..` when
/// `<exe>/../share/mojito/` exists.
///
/// An installed bundle lays itself out as `bin/`, `lib/mojito/std.mojoc`,
/// and `share/mojito/`, and ships the library's package and none of its
/// source, as upstream's toolchain ships `std.mojoc` and no `std`: its
/// library root names where the package's files are, not a directory.
///
/// Resolved once per process.
pub fn installed_prefix() -> Option<PathBuf> {
    static PREFIX: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    PREFIX
        .get_or_init(|| {
            let exe = std::env::current_exe().ok()?;
            let prefix = exe.parent()?.parent()?.to_path_buf();
            installed_share(&prefix).is_dir().then_some(prefix)
        })
        .clone()
}

/// The declared name of a top-level declaration statement (`def`/`struct`/`trait`/
/// `comptime`), or `None` for anything else.
fn declared_name(stmt: &Stmt) -> Option<&str> {
    match &stmt.kind {
        StmtKind::Def { name, .. }
        | StmtKind::Struct { name, .. }
        | StmtKind::Trait { name, .. }
        | StmtKind::Comptime { name, .. } => Some(name),
        _ => None,
    }
}

/// Whether the top-level `stmt` declares an item of `kind`.
const fn declares_kind(stmt: &Stmt, kind: LangItemKind) -> bool {
    matches!(
        (&stmt.kind, kind),
        (StmtKind::Struct { .. }, LangItemKind::Struct)
            | (StmtKind::Trait { .. }, LangItemKind::Trait)
            | (StmtKind::Def { .. }, LangItemKind::Function)
    )
}

fn expression_path(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Identifier(name) => Some(name.clone()),
        ExprKind::Member { object, field } => {
            Some(format!("{}.{}", expression_path(object)?, field))
        }
        _ => None,
    }
}

/// The `(namespace, member)` pairs a walk reads as qualified names
/// (`ns.member`, `ns.member(...)`, `ns.Member` in a type).
#[derive(Default)]
struct NamespaceUses(Vec<(String, String)>);

impl Visitor for NamespaceUses {
    fn visit_expr(&mut self, expr: &Expr) {
        if let ExprKind::Member {
            object,
            field: member,
        }
        | ExprKind::MethodCall {
            object,
            method: member,
            ..
        } = &expr.kind
            && let Some(namespace) = expression_path(object)
        {
            self.0.push((namespace, member.clone()));
        }
    }
}

fn namespace_member(
    object: &Expr,
    member: &str,
    namespaces: &HashMap<String, HashMap<String, String>>,
) -> Option<String> {
    namespaces
        .get(&expression_path(object)?)
        .and_then(|exports| exports.get(member))
        .cloned()
}

/// Replace an `assert cond[, message]` statement with the expression
/// statement of the call it denotes ([`debug_assert_call`]).
fn lower_assert(stmt: &mut Stmt) {
    if matches!(stmt.kind, StmtKind::Assert { .. })
        && let StmtKind::Assert { cond, message } =
            std::mem::replace(&mut stmt.kind, StmtKind::Pass)
    {
        stmt.kind = StmtKind::Expr(debug_assert_call(cond, message));
    }
}

/// The call an `assert cond[, message]` statement denotes, as upstream
/// emits it: the standard library's `debug_assert(cond[, message])`, bound
/// by its linked identity so a `debug_assert` the user declares does not
/// capture it. The call and its callee sit at the condition, where the
/// pin reports an assertion's location and a failed overload resolution.
fn debug_assert_call(cond: Expr, message: Option<Expr>) -> Expr {
    let (span, source) = (cond.span, cond.source.clone());
    let mut call = Expr::new(
        ExprKind::Call {
            name: LangItem::DebugAssert.linked().to_string(),
            param_args: Vec::new(),
            args: std::iter::once(cond).chain(message).collect(),
            kwargs: Vec::new(),
        },
        span,
    );
    call.source = source;
    call
}

#[allow(clippy::cognitive_complexity, reason = "TODO: split this pass")]
fn rewrite_stmt(
    stmt: &mut Stmt,
    names: &HashMap<String, String>,
    namespaces: &HashMap<String, HashMap<String, String>>,
) {
    lower_assert(stmt);
    match &mut stmt.kind {
        StmtKind::Def {
            name,
            type_params,
            params,
            raises_type,
            ret,
            ret_reference,
            where_clauses,
            body,
            decorators,
            ..
        } => {
            rename(name, names);
            for d in decorators {
                for a in &mut d.args {
                    rewrite_expr(a, names, namespaces);
                }
            }
            let (names, namespaces) = &without_parameter_names(names, namespaces, type_params);
            for tp in type_params {
                rewrite_type_param(tp, names, namespaces);
            }
            for p in &mut *params {
                rewrite_expr(&mut p.ty, names, namespaces);
                if let Some(v) = &mut p.default {
                    rewrite_expr(v, names, namespaces);
                }
            }
            if let Some(error) = raises_type {
                rewrite_expr(error, names, namespaces);
            }
            if let Some(ret) = ret {
                rewrite_expr(ret, names, namespaces);
            }
            for origin in ret_reference.iter_mut().flatten() {
                rewrite_expr(origin, names, namespaces);
            }
            for condition in where_clauses {
                rewrite_expr(condition, names, namespaces);
            }
            let locals =
                without_local_bindings(names, params.iter().map(|param| param.name.clone()), body);
            let local_namespaces = without_local_namespaces(
                namespaces,
                params.iter().map(|param| param.name.clone()),
                body,
            );
            rewrite_program(body, &locals, &local_namespaces);
        }
        StmtKind::Struct {
            name,
            type_params,
            conforms,
            callable_conformance,
            conformance_conditions,
            where_clauses,
            fields,
            associated,
            methods,
            enum_cases,
            decorators,
            ..
        } => {
            rename(name, names);
            for d in decorators {
                for a in &mut d.args {
                    rewrite_expr(a, names, namespaces);
                }
            }
            // A module-qualified entry (`m.Greet`) becomes the name of the
            // trait it resolves to, as `from m import Greet` spells it.
            for entry in conforms
                .iter_mut()
                .chain(conformance_conditions.iter_mut().map(|(entry, _)| entry))
            {
                rewrite_expr(entry, names, namespaces);
            }
            let (names, namespaces) = &without_parameter_names(names, namespaces, type_params);
            for tp in type_params {
                rewrite_type_param(tp, names, namespaces);
            }
            if let Some(callable) = callable_conformance {
                rewrite_expr(callable, names, namespaces);
            }
            for (_, condition) in conformance_conditions {
                rewrite_expr(condition, names, namespaces);
            }
            for condition in where_clauses {
                rewrite_expr(condition, names, namespaces);
            }
            for f in fields {
                rewrite_expr(&mut f.ty, names, namespaces);
            }
            for case in enum_cases.iter_mut().flatten() {
                for ty in &mut case.payload {
                    rewrite_expr(ty, names, namespaces);
                }
            }
            for a in associated {
                for parameter in &mut a.params {
                    rewrite_type_param(parameter, names, namespaces);
                }
                if let Some(ty) = &mut a.ty {
                    rewrite_expr(ty, names, namespaces);
                }
                for condition in &mut a.where_clauses {
                    rewrite_expr(condition, names, namespaces);
                }
                rewrite_expr(&mut a.value, names, namespaces);
            }
            for m in methods {
                let (names, namespaces) =
                    &without_parameter_names(names, namespaces, &m.type_params);
                for parameter in &mut m.type_params {
                    rewrite_type_param(parameter, names, namespaces);
                }
                for p in &mut m.params {
                    rewrite_expr(&mut p.ty, names, namespaces);
                    if let Some(v) = &mut p.default {
                        rewrite_expr(v, names, namespaces);
                    }
                }
                if let Some(error) = &mut m.raises_type {
                    rewrite_expr(error, names, namespaces);
                }
                if let Some(ret) = &mut m.ret {
                    rewrite_expr(ret, names, namespaces);
                }
                for origin in m.ret_reference.iter_mut().flatten() {
                    rewrite_expr(origin, names, namespaces);
                }
                if let Some(receiver) = &mut m.self_type {
                    rewrite_expr(receiver, names, namespaces);
                }
                for condition in &mut m.where_clauses {
                    rewrite_expr(condition, names, namespaces);
                }
                let locals = without_local_bindings(
                    names,
                    m.params.iter().map(|param| param.name.clone()),
                    &m.body,
                );
                let local_namespaces = without_local_namespaces(
                    namespaces,
                    m.params.iter().map(|param| param.name.clone()),
                    &m.body,
                );
                rewrite_program(&mut m.body, &locals, &local_namespaces);
            }
        }
        StmtKind::Trait {
            name,
            refines,
            methods,
            comptime_members,
        } => {
            rename(name, names);
            for entry in refines {
                rewrite_expr(entry, names, namespaces);
            }
            for m in methods {
                rewrite_trait_method(m, names, namespaces);
            }
            for c in comptime_members {
                for parameter in &mut c.params {
                    rewrite_type_param(parameter, names, namespaces);
                }
                rewrite_expr(&mut c.ty, names, namespaces);
                for condition in &mut c.where_clauses {
                    rewrite_expr(condition, names, namespaces);
                }
                if let Some(default) = &mut c.default {
                    rewrite_expr(default, names, namespaces);
                }
            }
        }
        StmtKind::VarDecl { ty, value, .. } => {
            if let Some(ty) = ty {
                rewrite_expr(ty, names, namespaces);
            }
            rewrite_expr(value, names, namespaces);
        }
        StmtKind::Comptime {
            name,
            type_params,
            ty,
            where_clauses,
            value,
        } => {
            rename(name, names);
            for parameter in type_params {
                rewrite_type_param(parameter, names, namespaces);
            }
            if let Some(ty) = ty {
                rewrite_expr(ty, names, namespaces);
            }
            for condition in where_clauses {
                rewrite_expr(condition, names, namespaces);
            }
            rewrite_expr(value, names, namespaces);
        }
        StmtKind::RefDecl { value, .. }
        | StmtKind::Assign { value, .. }
        | StmtKind::Raise(value)
        | StmtKind::Expr(value)
        | StmtKind::Return(Some(value)) => rewrite_expr(value, names, namespaces),
        StmtKind::SetPlace { place, value } | StmtKind::AugAssign { place, value, .. } => {
            rewrite_expr(place, names, namespaces);
            rewrite_expr(value, names, namespaces);
        }
        StmtKind::Destructure { target, value } => {
            for place in target.places_mut() {
                rewrite_expr(place, names, namespaces);
            }
            rewrite_expr(value, names, namespaces);
        }
        StmtKind::If { branches, orelse } | StmtKind::ComptimeIf { branches, orelse } => {
            for (c, b) in branches {
                rewrite_condition(c, names, namespaces);
                rewrite_program(b, names, namespaces);
            }
            if let Some(b) = orelse {
                rewrite_program(b, names, namespaces);
            }
        }
        StmtKind::While { cond, body, .. } => {
            rewrite_condition(cond, names, namespaces);
            rewrite_program(body, names, namespaces);
        }
        StmtKind::ComptimeAssert { cond, message } => {
            rewrite_expr(cond, names, namespaces);
            if let Some(message) = message {
                rewrite_expr(message, names, namespaces);
            }
        }
        StmtKind::Match { subject, cases } | StmtKind::ComptimeMatch { subject, cases, .. } => {
            rewrite_expr(subject, names, namespaces);
            for case in cases {
                for value in case.pattern.expressions_mut() {
                    rewrite_expr(value, names, namespaces);
                }
                if let Some(guard) = &mut case.guard {
                    rewrite_expr(guard, names, namespaces);
                }
                rewrite_program(&mut case.body, names, namespaces);
            }
        }
        StmtKind::For {
            target, iter, body, ..
        } => {
            for place in target.places_mut() {
                rewrite_expr(place, names, namespaces);
            }
            rewrite_expr(iter, names, namespaces);
            rewrite_program(body, names, namespaces);
        }
        StmtKind::ComptimeFor { iter, body, .. } => {
            rewrite_expr(iter, names, namespaces);
            rewrite_program(body, names, namespaces);
        }
        StmtKind::Try {
            body,
            except,
            orelse,
            finalbody,
        } => {
            rewrite_program(body, names, namespaces);
            if let Some((_, b)) = except {
                rewrite_program(b, names, namespaces);
            }
            if let Some(b) = orelse {
                rewrite_program(b, names, namespaces);
            }
            if let Some(b) = finalbody {
                rewrite_program(b, names, namespaces);
            }
        }
        StmtKind::With { items, body } => {
            for i in items {
                rewrite_expr(&mut i.context, names, namespaces);
            }
            rewrite_program(body, names, namespaces);
        }
        _ => {}
    }
}

/// Rewrite trait method `m`'s signature, parameter defaults, and default
/// body to the linked names.
fn rewrite_trait_method(
    m: &mut mojito_ast::ast::TraitMethod,
    names: &HashMap<String, String>,
    namespaces: &HashMap<String, HashMap<String, String>>,
) {
    for parameter in &mut m.type_params {
        rewrite_type_param(parameter, names, namespaces);
    }
    // A parameter default may read the method's own binders, which shadow
    // a module item of the same name.
    let (own_names, own_namespaces) = &without_parameter_names(names, namespaces, &m.type_params);
    for p in &mut m.params {
        rewrite_expr(&mut p.ty, names, namespaces);
        if let Some(v) = &mut p.default {
            rewrite_expr(v, own_names, own_namespaces);
        }
    }
    if let Some(error) = &mut m.raises_type {
        rewrite_expr(error, names, namespaces);
    }
    if let Some(ret) = &mut m.ret {
        rewrite_expr(ret, names, namespaces);
    }
    for origin in m.ret_reference.iter_mut().flatten() {
        rewrite_expr(origin, names, namespaces);
    }
    if let Some(receiver) = &mut m.self_type {
        rewrite_expr(receiver, names, namespaces);
    }
    for condition in &mut m.where_clauses {
        rewrite_expr(condition, names, namespaces);
    }
    if let Some(body) = &mut m.default_body {
        rewrite_program(body, names, namespaces);
    }
}

/// A condition's reads: the matched value and a pattern's embedded
/// expressions. The pattern's names are definitions, not reads.
fn rewrite_condition(
    condition: &mut mojito_ast::ast::Condition,
    names: &HashMap<String, String>,
    namespaces: &HashMap<String, HashMap<String, String>>,
) {
    if let Some(pattern) = condition.pattern_mut() {
        for value in pattern.expressions_mut() {
            rewrite_expr(value, names, namespaces);
        }
    }
    rewrite_expr(condition.value_mut(), names, namespaces);
}

fn read_and_parse_named(path: &Path, module_name: &str) -> Result<Vec<Stmt>, ModuleError> {
    let _read_parse = timing::span("read_parse");
    let src = std::fs::read_to_string(path).map_err(|err| ModuleError::Io {
        module: module_name.to_string(),
        err,
    })?;
    timing::count("modules", 1);
    timing::count("bytes", src.len() as u64);
    parse(&src).map_err(|err| ModuleError::Parse {
        module: module_name.to_string(),
        err,
    })
}

const PRELUDE_PATH: &str = "stdlib/std/prelude.mojo";

/// The support-file root of the installation at `prefix`.
fn installed_share(prefix: &Path) -> PathBuf {
    prefix.join("share").join("mojito")
}

/// Compiler-bundled declarations whose public identity is intentionally stable
/// and unqualified: the lang items the table keeps bare, and the names below.
/// Their implementation helpers remain module-qualified.
fn implicit_public_identity(module: &str, declaration: &str) -> Option<&'static str> {
    if let Some(item) = LangItem::find(module, declaration) {
        return (item.linked() == item.name()).then_some(item.linked());
    }
    match (module, declaration) {
        ("std.builtin.len", "Sized") => Some("Sized"),
        ("std.builtin.len", "SizedRaising") => Some("SizedRaising"),
        ("std.builtin.len", "len") => Some("len"),
        ("std.builtin.comparable", "Equatable") => Some("Equatable"),
        ("std.builtin.comparable", "Comparable") => Some("Comparable"),
        ("std.builtin.bool", "Boolable") => Some("Boolable"),
        ("std.builtin.int", "Indexer") => Some("Indexer"),
        ("std.builtin.int", "Intable") => Some("Intable"),
        ("std.builtin.floatable", "Floatable") => Some("Floatable"),
        ("std.builtin.identifiable", "Identifiable") => Some("Identifiable"),
        ("std.memory.pointer", "MutPointer") => Some("MutPointer"),
        ("std.memory.pointer", "ImmPointer") => Some("ImmPointer"),
        ("std.memory.pointer", "OptionalPointer") => Some("OptionalPointer"),
        ("std.memory.pointer", "OptionalMutPointer") => Some("OptionalMutPointer"),
        ("std.memory.pointer", "OptionalImmPointer") => Some("OptionalImmPointer"),
        ("std.memory.pointer", "OpaquePointer") => Some("OpaquePointer"),
        ("std.memory.pointer", "MutOpaquePointer") => Some("MutOpaquePointer"),
        ("std.memory.pointer", "ImmOpaquePointer") => Some("ImmOpaquePointer"),
        ("std.simd", "Scalar") => Some("Scalar"),
        ("std.simd", "Int") => Some("Int"),
        ("std.simd", "Int8") => Some("Int8"),
        ("std.simd", "UInt8") => Some("UInt8"),
        ("std.simd", "Int16") => Some("Int16"),
        ("std.simd", "UInt16") => Some("UInt16"),
        ("std.simd", "Int32") => Some("Int32"),
        ("std.simd", "UInt32") => Some("UInt32"),
        ("std.simd", "Int64") => Some("Int64"),
        ("std.simd", "UInt64") => Some("UInt64"),
        ("std.simd", "Float16") => Some("Float16"),
        ("std.simd", "Float32") => Some("Float32"),
        ("std.simd", "Float64") => Some("Float64"),
        ("std.simd", "Byte") => Some("Byte"),
        ("std.simd", "UInt") => Some("UInt"),
        ("std.simd", "BFloat16") => Some("BFloat16"),
        ("std.simd", "Float4_e2m1fn") => Some("Float4_e2m1fn"),
        ("std.simd", "Float8_e4m3fn") => Some("Float8_e4m3fn"),
        ("std.simd", "Float8_e4m3fnuz") => Some("Float8_e4m3fnuz"),
        ("std.simd", "Float8_e5m2") => Some("Float8_e5m2"),
        ("std.simd", "Float8_e5m2fnuz") => Some("Float8_e5m2fnuz"),
        ("std.simd", "Float8_e8m0fnu") => Some("Float8_e8m0fnu"),
        ("std.simd", "Int128") => Some("Int128"),
        ("std.simd", "Int256") => Some("Int256"),
        ("std.simd", "UInt128") => Some("UInt128"),
        ("std.simd", "UInt256") => Some("UInt256"),
        ("std.origin", "ImmOrigin") => Some("ImmOrigin"),
        ("std.origin", "MutOrigin") => Some("MutOrigin"),
        ("std.origin", "AnyOrigin") => Some("AnyOrigin"),
        ("std.origin", "ImmutAnyOrigin") => Some("ImmutAnyOrigin"),
        ("std.origin", "MutAnyOrigin") => Some("MutAnyOrigin"),
        ("std.origin", "OriginSet") => Some("OriginSet"),
        ("std.origin", "ImmStaticOrigin") => Some("ImmStaticOrigin"),
        ("std.origin", "UntrackedOrigin") => Some("UntrackedOrigin"),
        ("std.origin", "ImmUntrackedOrigin") => Some("ImmUntrackedOrigin"),
        ("std.origin", "MutUntrackedOrigin") => Some("MutUntrackedOrigin"),
        ("std.origin", "UnsafeAnyOrigin") => Some("UnsafeAnyOrigin"),
        ("std.origin", "MutUnsafeAnyOrigin") => Some("MutUnsafeAnyOrigin"),
        ("std.origin", "ImmUnsafeAnyOrigin") => Some("ImmUnsafeAnyOrigin"),
        ("std.builtin.value", "Defaultable") => Some("Defaultable"),
        ("std.builtin.value", "RegisterPassable") => Some("RegisterPassable"),
        ("std.builtin.value", "TrivialRegisterPassable") => Some("TrivialRegisterPassable"),
        ("std.math.math", "Absable") => Some("Absable"),
        ("std.math.math", "Roundable") => Some("Roundable"),
        ("std.hash.hash", "Hashable") => Some("Hashable"),
        ("std.collections.optional", "OptionalReg") => Some("OptionalReg"),
        ("std.format", "Writable") => Some("Writable"),
        ("std.format", "Writer") => Some("Writer"),
        ("std.format.repr", "repr") => Some("repr"),
        ("std.io.io", "print") => Some("print"),
        ("std.range", "range") => Some("range"),
        ("std.builtin.builtin_slice", "slice") => Some("slice"),
        ("std.iter", "next") => Some("next"),
        ("std.builtin.reversed", "reversed") => Some("reversed"),
        ("std.memory.alloc", "alloc") => Some("alloc"),
        _ => None,
    }
}

fn lexical_binding_name(statement: &Stmt) -> Option<&str> {
    match &statement.kind {
        StmtKind::VarDecl { name, .. }
        | StmtKind::RefDecl { name, .. }
        | StmtKind::Def { name, .. }
        | StmtKind::Struct { name, .. }
        | StmtKind::Trait { name, .. }
        | StmtKind::Comptime { name, .. } => Some(name),
        _ => None,
    }
}

fn read_and_parse(path: &Path) -> Result<Vec<Stmt>, ModuleError> {
    read_and_parse_named(path, &display(path))
}

/// Fail-fast parse of one linked source file (the root crate's `parse`
/// convenience, restated here so linking depends on the parser directly),
/// with each `enum`'s members generated from its cases.
fn parse(source: &str) -> Result<Vec<Stmt>, mojito_common::error::ParseError> {
    mojito_parser::enums::parse_module(source)
}
