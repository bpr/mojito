//! Declaration collection, signature construction, and body-checking support.

use super::decorators::DecoratorSite;
use super::origins::CallValues;
use super::patterns::StmtReach;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::DeclaredParam;
use mojito_ast::call::SpreadBinding;
use mojito_ast::lang_items::LangItem;
use mojito_types::ct::FuncSymbolRef;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{FuncTy, GenericFuncTy};
use mojito_types::types::{LitOriginMut, TyKind, nominal_parts};
use std::borrow::Cow;

/// A method body as its check binds and walks it, whether the method was
/// spelled or is a struct's wrapper of a trait default it inherits.
pub(super) struct MethodBody<'a> {
    pub(super) name: &'a str,
    /// Every declared parameter but the receiver, in order.
    pub(super) params: Vec<BodyParam<'a>>,
    pub(super) receiver: BodyReceiver,
    /// Whether the body initializes its `out self` receiver.
    pub(super) initializing: bool,
    /// The callable identity its transfer effects are committed under.
    pub(super) effect_key: String,
    pub(super) method_decls: &'a [ParamDecl],
    pub(super) ref_return: Option<mojito_types::origin::RefSig>,
    /// The return annotation a `return` re-resolves
    /// ([`Checker::body_return_annotation`]).
    pub(super) return_annotation: Option<(Expr, bool)>,
    /// Whether the method declares compile-time parameters of its own.
    pub(super) generic: bool,
    pub(super) ret_ty: &'a Ty,
    pub(super) body: &'a [Stmt],
}

/// A method's receiver as its body binds it.
#[derive(Clone, Copy)]
pub(super) struct BodyReceiver {
    /// Whether the body may write `self`.
    pub(super) writable: bool,
    /// Whether the receiver is lent to the body (`imm`, `mut`, or a bare
    /// `ref`), so its whole storage is the receiver's own origin
    /// ([`receiver_is_lent`]).
    pub(super) lent: bool,
}

/// A method parameter as its body binds it.
#[derive(Clone, Copy)]
pub(super) struct BodyParam<'a> {
    pub(super) name: &'a str,
    pub(super) kind: mojito_ast::ast::ParamKind,
    pub(super) convention: Option<ArgConvention>,
}

impl BodyParam<'_> {
    fn is_named_result(&self) -> bool {
        self.kind == mojito_ast::ast::ParamKind::Regular
            && self.convention == Some(ArgConvention::Out)
    }
}

pub(super) fn definitely_returns(body: &[Stmt], reach: &dyn Fn(&Stmt) -> StmtReach) -> bool {
    block_leaves(body, reach, false)
}

/// Whether `body` never completes normally, a `break` or `continue` of an
/// enclosing loop leaving it as a `return` does: what a `guard`'s `else`
/// must do before its `hlcf.unreachable` marker.
pub(super) fn definitely_exits(body: &[Stmt], reach: &dyn Fn(&Stmt) -> StmtReach) -> bool {
    block_leaves(body, reach, true)
}

/// Whether a receiver of `convention` under the `ref` clause `origin` is
/// lent to the body with an origin of its own, upstream's
/// `self_is_origin`: an `imm` or `mut` receiver, or a bare `ref` one. A
/// clause names the origin itself, and an owned or initialized receiver is
/// the body's storage.
pub(super) const fn receiver_is_lent(
    convention: Option<ArgConvention>,
    origin: Option<&[Expr]>,
) -> bool {
    match convention {
        None | Some(ArgConvention::Imm | ArgConvention::Mut) => true,
        Some(ArgConvention::Ref) => origin.is_none(),
        Some(ArgConvention::Var | ArgConvention::Out | ArgConvention::Deinit) => false,
    }
}

/// How many compile-time parameters a per-call clone of a declaration bakes,
/// which is what the overload rank charges a candidate for its signature
/// length. A callable-bounded parameter (`F: def() -> Int`) is not one: it
/// may remain on a concrete clone.
pub(super) fn baked_decl_count(decls: &[ParamDecl]) -> usize {
    decls
        .iter()
        .filter(|decl| {
            !matches!(
                decl,
                ParamDecl::Type {
                    callable_bound: Some(_),
                    ..
                }
            )
        })
        .count()
}

/// Whether a declaration bakes no compile-time parameter.
pub(super) fn decls_are_concrete(decls: &[ParamDecl]) -> bool {
    baked_decl_count(decls) == 0
}

/// Solve the type parameters a callable-bounded parameter's contract names
/// from the callable actually bound to it: `[T: AnyType, //, F: def() -> T]`
/// with `init_with: F` binds `F` to the argument's function type, and its
/// declared contract `def() -> T` then unifies against that type to bind
/// `T` (upstream's `Variant(init_with=factory)` inference).
pub(super) fn unify_through_callable_bounds(
    checker: &Checker,
    decls: &[ParamDecl],
    subst: &mut TySubst,
) -> Result<(), TypeError> {
    for decl in decls {
        let ParamDecl::Type {
            id,
            callable_bound: Some(bound),
            ..
        } = decl
        else {
            continue;
        };
        let Some(actual) = subst.get(id).cloned() else {
            continue;
        };
        // A callable struct, a closure's storage among them, binds by the
        // closure trait it declares.
        let actual = checker
            .declared_callable_contract(&actual)
            .unwrap_or(actual);
        // The contract's environment class is validated separately
        // (`validate_callable_parameter_bounds`); solving reads only the
        // parameter and result shapes.
        if let (
            Some(FuncTy {
                params: bound_params,
                ret: bound_ret,
                error: bound_error,
                ..
            }),
            Some(
                actual_func @ FuncTy {
                    params: actual_params,
                    ret: actual_ret,
                    ..
                },
            ),
        ) = (bound.as_func(), actual.as_func())
        {
            for (pattern, actual) in bound_params.iter().zip(actual_params) {
                unify(pattern, actual, subst, &default_literal)?;
            }
            unify(bound_ret, actual_ret, subst, &default_literal)?;
            if let Some(pattern) = bound_error {
                let raised = actual_func.raised_error().unwrap_or_else(Ty::never);
                unify(pattern, &raised, subst, &default_literal)?;
            }
        }
    }
    Ok(())
}

/// Whether some statement of `body` leaves it, per [`stmt_leaves`].
fn block_leaves(body: &[Stmt], reach: &dyn Fn(&Stmt) -> StmtReach, jumps: bool) -> bool {
    body.iter().any(|stmt| stmt_leaves(stmt, reach, jumps))
}

/// Whether `stmt` never completes normally, counting a `break` or
/// `continue` of the enclosing loop when `jumps` is set. A loop body is
/// never descended into, so an inner loop's own `break` does not count.
/// `reach` gives a `match` statement's coverage facts: whether its cases
/// cover every value of its subject, and which cases earlier ones already
/// cover; a case the subject cannot miss concludes it regardless.
fn stmt_leaves(stmt: &Stmt, reach: &dyn Fn(&Stmt) -> StmtReach, jumps: bool) -> bool {
    match &stmt.kind {
        StmtKind::Return(_) => true,
        StmtKind::Break | StmtKind::Continue => jumps,
        // Upstream's `hlcf.unreachable` is a terminator; the check rejects
        // one the statements before it may reach.
        StmtKind::Unreachable { .. } => true,
        // A `raise` diverges (it never falls through to the end), so for
        // reachability it behaves like a `return`.
        StmtKind::Raise(_) => true,
        // A call whose result is `Never` never returns.
        StmtKind::Expr(_) => reach(stmt).diverges,
        // A `comptime assert` whose condition folded to `False` fails in
        // every instance that reaches it.
        StmtKind::ComptimeAssert { .. } => reach(stmt).fails,
        // A `comptime if` reaches here only under source validation, where
        // no arm is assumed selected: every arm must return.
        StmtKind::If { branches, orelse } | StmtKind::ComptimeIf { branches, orelse } => {
            orelse
                .as_ref()
                .is_some_and(|e| block_leaves(e, reach, jumps))
                && branches.iter().all(|(_, b)| block_leaves(b, reach, jumps))
        }
        // A `match` falls through unless its cases cover the subject or a
        // case the subject cannot miss concludes it; then every case a value
        // reaches must return.
        StmtKind::Match { cases, .. } | StmtKind::ComptimeMatch { cases, .. } => {
            let reached = match_reach(stmt, cases, reach);
            reached.concluded
                && reached
                    .reachable(cases)
                    .all(|case| block_leaves(&case.body, reach, jumps))
        }
        // A `comptime for` reaches here only under source validation, where
        // it may unroll zero times: the pin judges the source body before
        // unrolling, so a loop never concludes one.
        StmtKind::ComptimeFor { .. } => false,
        // `while True:` leaves only through a `break` of its own; a
        // `return` or `raise` in its body leaves the function.
        StmtKind::While {
            cond:
                mojito_ast::ast::Condition::Expr(Expr {
                    kind: ExprKind::Bool(true),
                    ..
                }),
            body,
            ..
        } => !block_breaks_loop(body),
        // A `with` body runs exactly once (its desugar is a `try`/`finally`
        // whose cleanup cannot divert control), so it diverges iff the body does.
        StmtKind::With { body, .. } | StmtKind::Scope(body) => block_leaves(body, reach, jumps),
        // A `try` definitely diverges when: a `finally` does (it overrides every
        // path); or the **normal-completion** path diverges (the body — or, if the
        // body may complete, the `else`) *and* the **exceptional** path does (every
        // `except` handler diverges; with no handler, an uncaught raise itself
        // exits, so only the normal path can fall through).
        StmtKind::Try {
            body,
            handlers,
            orelse,
            finalbody,
        } => {
            if finalbody
                .as_ref()
                .is_some_and(|fb| block_leaves(fb, reach, jumps))
            {
                return true;
            }
            let normal = match orelse {
                Some(else_) => {
                    block_leaves(body, reach, jumps) || block_leaves(else_, reach, jumps)
                }
                None => block_leaves(body, reach, jumps),
            };
            let exceptional = handlers
                .iter()
                .all(|handler| block_leaves(&handler.body, reach, jumps));
            normal && exceptional
        }
        _ => false,
    }
}

/// Whether a `break` in `body` leaves the loop `body` belongs to: one not
/// nested in an inner runtime loop, which owns it.
fn block_breaks_loop(body: &[Stmt]) -> bool {
    body.iter().any(|stmt| match &stmt.kind {
        StmtKind::Break => true,
        StmtKind::If { branches, orelse } | StmtKind::ComptimeIf { branches, orelse } => {
            branches.iter().any(|(_, body)| block_breaks_loop(body))
                || orelse.as_deref().is_some_and(block_breaks_loop)
        }
        StmtKind::Match { cases, .. } | StmtKind::ComptimeMatch { cases, .. } => {
            cases.iter().any(|case| block_breaks_loop(&case.body))
        }
        StmtKind::While { orelse, .. } | StmtKind::For { orelse, .. } => {
            orelse.as_deref().is_some_and(block_breaks_loop)
        }
        StmtKind::ComptimeFor { body, .. }
        | StmtKind::With { body, .. }
        | StmtKind::Guard { orelse: body, .. }
        | StmtKind::Scope(body) => block_breaks_loop(body),
        StmtKind::Try {
            body,
            handlers,
            orelse,
            finalbody,
        } => {
            block_breaks_loop(body)
                || handlers
                    .iter()
                    .any(|handler| block_breaks_loop(&handler.body))
                || orelse.as_deref().is_some_and(block_breaks_loop)
                || finalbody.as_deref().is_some_and(block_breaks_loop)
        }
        _ => false,
    })
}

/// The coverage facts of the `match` statement `stmt` with `cases`: it
/// never falls through when the check proved its cases cover the subject,
/// or when an unguarded case the subject cannot miss concludes it.
pub(super) fn match_reach(
    stmt: &Stmt,
    cases: &[mojito_ast::ast::MatchCase],
    reach: &dyn Fn(&Stmt) -> StmtReach,
) -> StmtReach {
    let mut reached = reach(stmt);
    reached.concluded |= cases
        .iter()
        .any(|case| case.guard.is_none() && super::patterns::irrefutable(&case.pattern));
    reached
}

/// Conservative definite-initialization check for a named `out` result. A
/// value-returning path supplies the result directly; a fallthrough or bare
/// return path must assign the named result first.
pub(super) fn definitely_initializes_named_result(
    body: &[Stmt],
    name: &str,
    reach: &dyn Fn(&Stmt) -> StmtReach,
) -> bool {
    let mut initialized = false;
    for stmt in body {
        match &stmt.kind {
            StmtKind::Assign { name: target, .. } if target == name => {
                initialized = true;
            }
            // `__mlir_op.`lit.ownership.mark_initialized`(
            // __get_mvalue_as_litref(result))`: the result is defined from
            // here, its storage written through pointers.
            StmtKind::Expr(expr)
                if marked_place(expr).is_some_and(
                    |place| matches!(&place.kind, ExprKind::Identifier(marked) if marked == name),
                ) =>
            {
                initialized = true;
            }
            StmtKind::Return(Some(_)) | StmtKind::Raise(_) => return true,
            // A call whose result is `Never` never completes, so it
            // produces no result to initialize.
            StmtKind::Expr(_) if reach(stmt).diverges => return true,
            StmtKind::ComptimeAssert { .. } if reach(stmt).fails => return true,
            StmtKind::Return(None) => return initialized,
            // No path continues past upstream's `hlcf.unreachable`.
            StmtKind::Unreachable { .. } => return true,
            StmtKind::Scope(body) => {
                initialized |= definitely_initializes_named_result(body, name, reach);
            }
            // A guard's `else` leaves; every way it does must have the
            // result, and the continuation goes on as before.
            StmtKind::Guard { orelse, .. }
                if !definitely_initializes_named_result(orelse, name, reach) =>
            {
                return false;
            }
            StmtKind::If { branches, orelse } | StmtKind::ComptimeIf { branches, orelse } => {
                let Some(orelse) = orelse else { continue };
                if branches
                    .iter()
                    .all(|(_, branch)| definitely_initializes_named_result(branch, name, reach))
                    && definitely_initializes_named_result(orelse, name, reach)
                {
                    return true;
                }
            }
            StmtKind::Match { cases, .. } | StmtKind::ComptimeMatch { cases, .. } => {
                let reached = match_reach(stmt, cases, reach);
                if reached.concluded
                    && reached
                        .reachable(cases)
                        .all(|case| definitely_initializes_named_result(&case.body, name, reach))
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    initialized
}

/// Whether every normally completing path initializes `self.field`. A raised
/// path does not produce a value and therefore need not initialize the field;
/// every explicit return and every fallthrough path does. Loops are treated as
/// possibly executing zero times.
pub(super) fn definitely_initializes_self_field(
    body: &[Stmt],
    field: &str,
    reach: &dyn Fn(&Stmt) -> StmtReach,
) -> bool {
    let flow = init_field_flow(body, field, false, reach);
    flow.valid && flow.normal.is_none_or(|initialized| initialized)
}

/// The names a method's arguments bind in its signature: its receiver
/// (`self`) and each parameter, which a `where` clause may read.
pub(super) fn method_arguments(method: &Method) -> Vec<&str> {
    method
        .has_self
        .then_some("self")
        .into_iter()
        .chain(
            method
                .params
                .iter()
                .map(|param| param.name.trim_start_matches('*')),
        )
        .collect()
}

/// Upstream's declaration rule for an operator special method `name` (a
/// struct method or trait requirement, `receiver` when it takes `self`):
/// its operands, the receiver and every parameter but a named result, must
/// number what its operator takes, and it must not be static.
pub(super) fn check_operator_method(
    name: &str,
    receiver: bool,
    params: &[FnParam],
) -> Result<(), TypeError> {
    let Some(operands) = mojito_ast::ast::operator_method_operands(name) else {
        return Ok(());
    };
    let count = usize::from(receiver)
        + params
            .iter()
            .filter(|param| !DeclaredParam::is_named_result(*param))
            .count();
    let shown = if name == "__del__" {
        "__deinit__"
    } else {
        name
    };
    let plural = |n: usize| if n == 1 { "operand" } else { "operands" };
    let (min, max) = (*operands.start(), *operands.end());
    let message = if min == max && count != min {
        Some(format!("'{shown}' requires {min} {}", plural(min)))
    } else if count < min {
        Some(format!("'{shown}' requires at least {min} {}", plural(min)))
    } else if count > max {
        Some(format!("'{shown}' requires at most {max} {}", plural(max)))
    } else {
        (!receiver).then(|| {
            "special method must not be a static method; remove the static method decorator"
                .to_string()
        })
    };
    message.map_or(Ok(()), |message| {
        Err(TypeError::InvalidSpecialMethod(message))
    })
}

/// The rule [`check_operator_method`] states for a global or nested
/// function: an operator special method `name` must be a method.
pub(super) fn check_operator_function(name: &str) -> Result<(), TypeError> {
    match mojito_ast::ast::operator_method_operands(name) {
        Some(_) => Err(TypeError::InvalidSpecialMethod(format!(
            "'{name}' must be a method, not a global function"
        ))),
        None => Ok(()),
    }
}

/// The collector part of a method signature — its `*args` and `**kwargs`
/// collectors and the keyword-only boundary a `*args` collector sets — built
/// alike for a struct method and a trait requirement, so a witness compares
/// against its requirement field for field.
pub(super) struct Collectors {
    pub(super) variadic: Option<Ty>,
    pub(super) variadic_index: Option<usize>,
    pub(super) variadic_convention: Option<ArgConvention>,
    pub(super) variadic_name: Option<String>,
    pub(super) kw_variadic: Option<Ty>,
    pub(super) kw_variadic_index: Option<usize>,
    pub(super) keyword_only: Option<usize>,
}

impl Collectors {
    /// `keyword_only` is the declared `*` marker; `all_types` the resolved
    /// type of every parameter in `params`.
    pub(super) fn of(params: &[FnParam], keyword_only: Option<usize>, all_types: &[Ty]) -> Self {
        let position = |kind| params.iter().position(|p| p.kind == kind);
        let variadic_idx = position(mojito_ast::ast::ParamKind::Variadic);
        let kw_variadic_idx = position(mojito_ast::ast::ParamKind::KwVariadic);
        Self {
            variadic: variadic_idx.map(|index| all_types[index].clone()),
            variadic_index: regular_marker_index(params, variadic_idx),
            variadic_convention: variadic_idx.and_then(|index| params[index].convention),
            variadic_name: variadic_idx.map(|index| params[index].name.clone()),
            kw_variadic: kw_variadic_idx.map(|index| all_types[index].clone()),
            kw_variadic_index: kw_variadic_idx,
            keyword_only: effective_keyword_only_index(params, keyword_only, variadic_idx),
        }
    }
}

/// The pin's verdict on a construction no declared initializer matches
/// (`MutOrigin(o)`, whose `Origin` declares no conversion to a mutable
/// origin).
pub(in crate::checker) fn no_constructor_match(name: &str) -> TypeError {
    constructor_miss(name, OverloadSelect::NoMatch, None, None)
}

/// The `ref` clause of `sig`'s first parameter and the own origin binder it
/// names (`ref[o] x` of `__init__[o: Origin](out self, ref[o] x: Int)`),
/// when it names one: the source of a conversion through `sig` lends that
/// binder its place.
pub(super) fn own_reference_binder(
    sig: &MethodSig,
) -> Option<(
    &mojito_types::origin::RefSig,
    mojito_types::origin::OriginParamId,
)> {
    let signature = sig.ref_params.first()?.as_ref()?;
    match signature.origin {
        mojito_types::origin::SigOrigin::Bound(mojito_types::origin::Origin::Param(id))
            if super::origins::declared_origin_binders(&sig.declared).any(|own| own == id) =>
        {
            Some((signature, id))
        }
        _ => None,
    }
}

/// Why a construction selected no constructor: the availability clause of a
/// candidate the arguments would have selected, a candidate's failed
/// binding, or a bare miss.
fn constructor_miss(
    name: &str,
    kind: OverloadSelect,
    binding_failure: Option<&TypeError>,
    unavailable: Option<TypeError>,
) -> TypeError {
    const NO_MATCH: &str = "no constructor overload matches the supplied arguments";
    match (kind, binding_failure, unavailable) {
        (OverloadSelect::Ambiguous, ..) => TypeError::BadCall {
            func: name.to_string(),
            reason: "ambiguous overloaded constructor call".to_string(),
        },
        (OverloadSelect::NoMatch, None, Some(unavailable)) => unavailable,
        (OverloadSelect::NoMatch, Some(error), _) => TypeError::BadCall {
            func: name.to_string(),
            reason: format!("{NO_MATCH} ({error})"),
        },
        (OverloadSelect::NoMatch, None, None) => TypeError::BadCall {
            func: name.to_string(),
            reason: NO_MATCH.to_string(),
        },
    }
}

/// The place the `__mlir_op` statement `lit.ownership.mark_initialized` marks
/// (`__get_mvalue_as_litref(place)`), when `expr` is that statement.
fn marked_place(expr: &Expr) -> Option<&Expr> {
    let ExprKind::MethodCall {
        object,
        method,
        args,
        kwargs,
    } = &expr.kind
    else {
        return None;
    };
    if !matches!(&object.kind, ExprKind::Identifier(name) if name == "__mlir_op")
        || method != "lit.ownership.mark_initialized"
        || !kwargs.is_empty()
    {
        return None;
    }
    match args.as_slice() {
        [
            Expr {
                kind: ExprKind::Call { name, args, .. },
                ..
            },
        ] if name == "__get_mvalue_as_litref" => match args.as_slice() {
            [place] => Some(place),
            _ => None,
        },
        _ => None,
    }
}

/// Whether `expr` marks `self.<field>`, or `self` whole, initialized.
fn marks_initialized(expr: &Expr, field: &str) -> bool {
    let is_self = |expr: &Expr| matches!(&expr.kind, ExprKind::Identifier(name) if name == "self");
    marked_place(expr).is_some_and(|place| {
        is_self(place)
            || matches!(&place.kind, ExprKind::Member { object, field: marked }
                if marked == field && is_self(object))
    })
}

/// The mutability the `mut=` argument among an `Origin` application's
/// `args` spells: a literal's, or the binder it names, else one left to
/// inference.
fn origin_mut_argument(args: &[mojito_ast::ast::ParamArg]) -> OriginMutability {
    use mojito_ast::ast::ParamArg;
    match origin_mut_source(args) {
        Some(ParamArg::Value(expression)) => match &expression.kind {
            ExprKind::Bool(fixed) => OriginMutability::Fixed(*fixed),
            ExprKind::Identifier(binder) => OriginMutability::Binder(ParamRef::unbound(binder)),
            _ => OriginMutability::Binder(ParamRef::unbound("_")),
        },
        _ => OriginMutability::Binder(ParamRef::unbound("_")),
    }
}

/// The `mut` argument an `Origin[...]` bracket `args` spells, by keyword
/// only: upstream's `mut` is infer-only, so no positional argument binds it.
fn origin_mut_source(args: &[mojito_ast::ast::ParamArg]) -> Option<&mojito_ast::ast::ParamArg> {
    args.iter().find_map(|argument| match argument {
        mojito_ast::ast::ParamArg::Named { name, value } if name == "mut" => Some(value.as_ref()),
        _ => None,
    })
}

/// The type an origin binder declares: the `Origin` struct (or an
/// `OriginSet`), with the raw sibling binder its `_mlir_origin` argument
/// names, if any, or the raw `!lit.origin<m>` attribute upstream's `Origin`
/// holds as `_mlir_origin`.
enum OriginBinderType {
    Origin(
        OriginMutability,
        Option<mojito_types::origin::OriginParamId>,
    ),
    Lit(OriginMutability),
}

#[derive(Clone, Copy)]
struct InitFieldFlow {
    /// Initialization state on normal fallthrough, or `None` when no path falls
    /// through (all paths returned or raised).
    normal: Option<bool>,
    /// Every value-producing exit seen so far was initialized.
    valid: bool,
}

fn init_field_flow(
    body: &[Stmt],
    field: &str,
    mut initialized: bool,
    reach: &dyn Fn(&Stmt) -> StmtReach,
) -> InitFieldFlow {
    let mut valid = true;
    for stmt in body {
        match &stmt.kind {
            StmtKind::SetPlace { place, .. }
                if matches!(
                    &place.kind,
                    ExprKind::Member { object, field: assigned }
                        if assigned == field
                            && matches!(&object.kind, ExprKind::Identifier(name) if name == "self")
                ) =>
            {
                initialized = true;
            }
            // `self = value` initializes every field, as upstream's
            // `__init__` may assign its whole `out self`.
            StmtKind::Assign { name, .. } if name == "self" => {
                initialized = true;
            }
            // `__mlir_op.`lit.ownership.mark_initialized`(__get_mvalue_as_litref(
            // self.field))`, or over `self` whole, initializes the field.
            StmtKind::Expr(expr) if marks_initialized(expr, field) => {
                initialized = true;
            }
            // `return value` initializes the whole `out self` with the value.
            StmtKind::Return(value) => {
                return InitFieldFlow {
                    normal: None,
                    valid: valid && (initialized || value.is_some()),
                };
            }
            StmtKind::Raise(_) | StmtKind::Unreachable { .. } => {
                return InitFieldFlow {
                    normal: None,
                    valid,
                };
            }
            // A guard's `else` never falls through, so only its exits
            // matter; the continuation keeps the state before it.
            StmtKind::Guard { orelse, .. } => {
                valid &= init_field_flow(orelse, field, initialized, reach).valid;
            }
            StmtKind::ComptimeAssert { .. } if reach(stmt).fails => {
                return InitFieldFlow {
                    normal: None,
                    valid,
                };
            }
            // A call whose result is `Never` never completes.
            StmtKind::Expr(_) if reach(stmt).diverges => {
                return InitFieldFlow {
                    normal: None,
                    valid,
                };
            }
            // A kept `comptime if` is checked as its runtime counterpart: the
            // condition is opaque, so every arm must initialize.
            StmtKind::If { branches, orelse } | StmtKind::ComptimeIf { branches, orelse } => {
                let mut flows: Vec<_> = branches
                    .iter()
                    .map(|(_, branch)| init_field_flow(branch, field, initialized, reach))
                    .collect();
                flows.push(match orelse {
                    Some(orelse) => init_field_flow(orelse, field, initialized, reach),
                    None => InitFieldFlow {
                        normal: Some(initialized),
                        valid: true,
                    },
                });
                valid &= flows.iter().all(|flow| flow.valid);
                let mut normal_paths = flows.iter().filter_map(|flow| flow.normal);
                initialized = match normal_paths.next() {
                    Some(first) => normal_paths.fold(first, |all, state| all && state),
                    None => {
                        return InitFieldFlow {
                            normal: None,
                            valid,
                        };
                    }
                };
            }
            // A `match` is a branch per case a value reaches, plus the
            // fall-through when no case concludes it.
            StmtKind::Match { cases, .. } | StmtKind::ComptimeMatch { cases, .. } => {
                let reached = match_reach(stmt, cases, reach);
                let mut flows: Vec<_> = reached
                    .reachable(cases)
                    .map(|case| init_field_flow(&case.body, field, initialized, reach))
                    .collect();
                if !reached.concluded {
                    flows.push(InitFieldFlow {
                        normal: Some(initialized),
                        valid: true,
                    });
                }
                valid &= flows.iter().all(|flow| flow.valid);
                let mut normal_paths = flows.iter().filter_map(|flow| flow.normal);
                initialized = match normal_paths.next() {
                    Some(first) => normal_paths.fold(first, |all, state| all && state),
                    None => {
                        return InitFieldFlow {
                            normal: None,
                            valid,
                        };
                    }
                };
            }
            // A loop may execute zero times, and a `break` skips its `else`,
            // so assignments in either cannot establish initialization after
            // the loop. Returns inside them still have to be safe.
            StmtKind::While { body, orelse, .. } | StmtKind::For { body, orelse, .. } => {
                valid &= init_field_flow(body, field, initialized, reach).valid;
                if let Some(orelse) = orelse {
                    valid &= init_field_flow(orelse, field, initialized, reach).valid;
                }
            }
            // A `with` body, like a kept compile-time block, runs exactly
            // once, straight through.
            StmtKind::With { body, .. } | StmtKind::Scope(body) => {
                let flow = init_field_flow(body, field, initialized, reach);
                valid &= flow.valid;
                match flow.normal {
                    Some(state) => initialized = state,
                    None => {
                        return InitFieldFlow {
                            normal: None,
                            valid,
                        };
                    }
                }
            }
            StmtKind::Try {
                body,
                handlers,
                orelse,
                finalbody,
            } => {
                let body_flow = init_field_flow(body, field, initialized, reach);
                valid &= body_flow.valid;
                let normal_flow = body_flow.normal.map(|state| match orelse {
                    Some(orelse) => init_field_flow(orelse, field, state, reach),
                    None => InitFieldFlow {
                        normal: Some(state),
                        valid: true,
                    },
                });
                let exceptional_flows: Vec<_> = handlers
                    .iter()
                    .map(|handler| init_field_flow(&handler.body, field, initialized, reach))
                    .collect();
                valid &= normal_flow.is_none_or(|flow| flow.valid)
                    && exceptional_flows.iter().all(|flow| flow.valid);

                let mut exits: Vec<bool> = normal_flow
                    .and_then(|flow| flow.normal)
                    .into_iter()
                    .chain(exceptional_flows.iter().filter_map(|flow| flow.normal))
                    .collect();
                if handlers.is_empty() && body_flow.normal.is_none() {
                    exits.clear();
                }
                if let Some(finalbody) = finalbody {
                    let starts = if exits.is_empty() {
                        vec![initialized]
                    } else {
                        exits
                    };
                    let final_flows: Vec<_> = starts
                        .into_iter()
                        .map(|state| init_field_flow(finalbody, field, state, reach))
                        .collect();
                    valid &= final_flows.iter().all(|flow| flow.valid);
                    exits = final_flows.iter().filter_map(|flow| flow.normal).collect();
                }
                if exits.is_empty() {
                    return InitFieldFlow {
                        normal: None,
                        valid,
                    };
                }
                initialized = exits.into_iter().all(|state| state);
            }
            _ => {}
        }
    }
    InitFieldFlow {
        normal: Some(initialized),
        valid,
    }
}

/// Method/function signature classification and body checking moved from `checker.rs`.
impl Checker {
    pub(super) fn method_sig(
        &self,
        method: &Method,
        decls: Vec<ParamDecl>,
        all_types: &[Ty],
        availability: Vec<GenericConstraint>,
    ) -> Result<MethodSig, TypeError> {
        let error = self.declared_error(method.raises, method.raises_type.as_ref())?;
        let collectors = Collectors::of(&method.params, method.keyword_only, all_types);
        let regular: Vec<_> = method
            .params
            .iter()
            .enumerate()
            .filter(|(_, p)| p.kind == mojito_ast::ast::ParamKind::Regular && !p.is_named_result())
            .collect();
        let regular_params: Vec<&FnParam> = regular.iter().map(|(_, param)| *param).collect();
        let named_result = mojito_ast::ast::named_result(&method.params);
        let ret = method.ret.as_ref();
        let self_ref = lower_ref_convention_sig(
            method.self_convention,
            method.self_origin.as_ref(),
            &self.enclosing_param_decls,
            &regular_params,
            self.enclosing_struct_type_params.get(),
            self,
        )?;
        let default_solves = regular
            .iter()
            .map(|(index, p)| {
                p.default.as_ref().and_then(|default| {
                    self.signature_default_solve((&p.name, default), &all_types[*index], &decls)
                })
            })
            .collect();
        let sig = MethodSig {
            availability,
            declared: decls,
            has_self: method.has_self,
            params: regular
                .iter()
                .map(|(index, _)| all_types[*index].clone())
                .collect(),
            names: regular.iter().map(|(_, p)| p.name.clone()).collect(),
            required: required_mask(
                &regular.iter().map(|(_, p)| *p).collect::<Vec<_>>(),
                collectors.keyword_only,
            )?,
            defaults: regular
                .iter()
                .map(|(_, p)| {
                    p.default.as_ref().map(|default| {
                        mojito_checked::checked::CheckedConst::from_expr(default)
                            .map_or(SignatureDefault::Evaluated, SignatureDefault::Constant)
                    })
                })
                .collect(),
            default_solves,
            variadic: collectors.variadic,
            variadic_index: collectors.variadic_index,
            variadic_convention: collectors.variadic_convention,
            variadic_name: collectors.variadic_name,
            kw_variadic: collectors.kw_variadic,
            kw_variadic_index: collectors.kw_variadic_index,
            positional_only: regular_marker_index(&method.params, method.positional_only),
            keyword_only: collectors.keyword_only,
            conventions: regular.iter().map(|(_, p)| p.convention).collect(),
            ret: match &ret {
                Some(referent) if method.ret_reference.is_some() => {
                    self.emit_expr_type(referent)?
                }
                // `$`-mangled generated methods rebind already-checked
                // annotations with origins legitimately erased.
                Some(ret) if method.name.contains('$') => {
                    self.resolve_generated_return_annotation(ret)?
                }
                Some(ret) => self.resolve_return_annotation(ret)?,
                None => match named_result {
                    Some(result) => self.ty_from_anno(&result.ty)?,
                    None => Ty::none(),
                },
            },
            raises: error.as_ref().is_some_and(|ty| *ty != TyKind::Never),
            error,
            self_convention: method.self_convention,
            refined_self: self.refined_receiver(method)?,
            custom_self: self.custom_receiver(method)?,
            ref_params: lower_ref_param_sigs(
                &self.enclosing_param_decls,
                &regular_params,
                self.enclosing_struct_type_params.get(),
                self,
            )?,
            ref_return: method
                .ret_reference
                .as_ref()
                .map(|origin| {
                    self.lower_ref_sig_resolved(
                        origin,
                        &self.enclosing_param_decls,
                        &regular_params,
                        self.enclosing_struct_type_params.get(),
                        super::origins::pack_collector(&method.params),
                    )
                })
                .transpose()?,
            view_return_interior: view_return_interior_tags(
                value_result(method.ret.as_ref(), method.ret_reference.as_ref()),
                self,
            ),
            view_return: self.view_return_origins(
                value_result(method.ret.as_ref(), method.ret_reference.as_ref()),
                &self.enclosing_param_decls,
                &regular_params,
                self.enclosing_struct_type_params.get(),
                method.self_convention,
                self_ref.as_ref(),
            ),
            implicit: method
                .decorators
                .iter()
                .any(|decorator| decorator.path.len() == 1 && decorator.path[0] == "implicit"),
            // Populated by struct signature registration, which has the
            // enclosing struct's resolved field types in hand.
            origin_binders: regular_params
                .iter()
                .map(|param| self.reference_parameter_struct_binder(param.origin.as_deref()))
                .collect(),
            synthesized_default: matches!(
                method.provenance,
                mojito_ast::ast::MethodProvenance::SynthesizedDefault(_)
            ),
            nested_origins: NestedOrigins::of(&method.decorators),
            overload: None,
            generated: false,
            self_ref,
        };
        super::origins::check_member_view_return(&sig.view_return, &sig.ret, true)?;
        Ok(sig)
    }

    /// The refined result type an initializer's `out self` annotation
    /// declares (`out self: W[2]`), checked against the pin's receiver
    /// rules: an instance of the enclosing struct whose argument at each
    /// position is that position's own binder or names none of the struct's.
    /// `None` when the receiver is unannotated or spelled at `Self`.
    fn refined_receiver(&self, method: &Method) -> Result<Option<Ty>, TypeError> {
        let (Some(annotation), Some(self_ty)) = (&method.self_type, &self.self_ty) else {
            return Ok(None);
        };
        if method.self_convention != Some(ArgConvention::Out)
            && mojito_ast::ast::allows_custom_self_type(&method.decorators)
        {
            return Ok(None);
        }
        // An annotation may name an earlier argument's place only the body
        // can resolve (`origin_of(iterable)`), as a return annotation may.
        let saved = self.signature_origin_leniency.replace(true);
        let refined = self.ty_from_anno(annotation);
        self.signature_origin_leniency.set(saved);
        let refined = refined?;
        if refined == *self_ty {
            return Ok(None);
        }
        if method.self_convention != Some(ArgConvention::Out) {
            return Err(TypeError::InvalidReceiver(
                "'self' argument must have type 'Self'; use a 'where' clause to constrain the \
                 'Self' type instead"
                    .to_string(),
            ));
        }
        let not_an_instance = || {
            TypeError::InvalidReceiver(format!(
                "'self' argument must have type '{self_ty}', but actually has type '{refined}'"
            ))
        };
        let (Some((name, own)), Some((refined_name, arguments))) = (
            mojito_types::types::nominal_parts(self_ty),
            mojito_types::types::nominal_parts(&refined),
        ) else {
            return Err(not_an_instance());
        };
        if name != refined_name {
            return Err(not_an_instance());
        }
        let (decls, own, arguments) = match self.structs.get(name) {
            Some(info) => (
                info.decls().into_owned(),
                info.view_arguments(&own).into_owned(),
                info.view_arguments(&arguments).into_owned(),
            ),
            None => (Vec::new(), own.into_owned(), arguments.into_owned()),
        };
        for ((binder, argument), decl) in own.iter().zip(arguments.iter()).zip(&decls) {
            if argument == binder {
                continue;
            }
            if mentioned_binder(argument, &decls).is_some() {
                return Err(TypeError::InvalidReceiver(format!(
                    "cannot use Self parameter '{argument}' in constructor whose result defines \
                     it to '{}'",
                    decl.name()
                )));
            }
        }
        Ok(Some(refined))
    }

    /// The declared type of method `method`'s receiver under
    /// `@__allow_legacy_custom_self_type` (`self: Pointer[U, _]`): argument
    /// 0, resolved as a parameter's annotation is, which must apply the
    /// enclosing struct (after alias resolution). `None` without the
    /// decorator, on an `out self`, and for an annotation spelling `Self`.
    pub(super) fn custom_receiver(&self, method: &Method) -> Result<Option<Ty>, TypeError> {
        let (Some(annotation), Some(self_ty)) = (&method.self_type, &self.self_ty) else {
            return Ok(None);
        };
        if !method.has_self
            || method.self_convention == Some(ArgConvention::Out)
            || !mojito_ast::ast::allows_custom_self_type(&method.decorators)
        {
            return Ok(None);
        }
        self.resolving_parameter_annotation.set(true);
        let resolved =
            self.resolve_storage_annotation(annotation, super::StorageStrictness::AllowBare);
        self.resolving_parameter_annotation.set(false);
        let resolved = resolved?;
        if resolved == *self_ty {
            return Ok(None);
        }
        let applies_self = nominal_parts(self_ty)
            .zip(nominal_parts(&resolved))
            .is_some_and(|((name, _), (custom, _))| name == custom);
        if !applies_self {
            return Err(TypeError::InvalidReceiver(format!(
                "'self' argument must have type '{self_ty}', but actually has type '{resolved}'"
            )));
        }
        Ok(Some(resolved))
    }

    /// The type a method signature's scope declares `self` at: its custom
    /// receiver type ([`Self::custom_receiver`]) or `Self`; `None` for a
    /// static method.
    pub(super) fn signature_receiver(&self, method: &Method) -> Result<Option<Ty>, TypeError> {
        if !method.has_self {
            return Ok(None);
        }
        Ok(self
            .custom_receiver(method)?
            .or_else(|| self.self_ty.clone()))
    }

    /// Classify a `[...]` parameter list into type and value parameters, and
    /// validate them: names must be distinct; a single bound naming a type
    /// (a scalar, a registered struct, an alias of a type, or an earlier type
    /// binder of the same list) is a **value** parameter; otherwise the bounds
    /// must all name traits (built-in or user), giving a **type** parameter. The
    /// parser guarantees each parameter carries at least one `: bound` (Mojo has
    /// no unconstrained parameters).
    /// `owner` names the declaration whose binders these are
    /// ([`binder_owner`]/[`Self::method_binder_owner`]); a default may reference the
    /// value parameters declared before it.
    ///
    /// This is the argument view of the list ([`ParamDecl::argument_binders`]):
    /// a function, method, alias, or callable type's list leaves out its origin
    /// binders until its calls bind them in declared order. Each binder keeps
    /// the slot of its declared position ([`Self::classify_param_list`]).
    pub(super) fn classify_params(
        &self,
        owner: &str,
        tps: &[mojito_ast::ast::TypeParam],
    ) -> Result<Vec<ParamDecl>, TypeError> {
        self.classify_param_list(owner, tps)
            .map(|decls| ParamDecl::argument_decls(&decls))
    }

    /// [`Self::classify_params`]'s whole list, in declared order: each
    /// `Origin`/`OriginSet` parameter a [`ParamDecl::Origin`] and the `Bool`
    /// binding one's `mut=` an infer-only value binder, as upstream declares
    /// them. A `where` clause names only the argument binders.
    pub(super) fn classify_param_list(
        &self,
        owner: &str,
        tps: &[mojito_ast::ast::TypeParam],
    ) -> Result<Vec<ParamDecl>, TypeError> {
        self.classify_param_list_after(owner, tps, 0)
    }

    /// [`Self::classify_param_list`] for a list declared inside `enclosing`
    /// binders (a method's, inside its struct's): each origin binder is
    /// numbered past them, as the signature the list declares resolves it
    /// ([`Self::enclosing_origin_type_param`]).
    pub(super) fn classify_param_list_after(
        &self,
        owner: &str,
        tps: &[mojito_ast::ast::TypeParam],
        enclosing: usize,
    ) -> Result<Vec<ParamDecl>, TypeError> {
        self.push_param_scope(&[]);
        let classified = self.classify_params_in_scope(owner, tps, enclosing);
        self.pop_param_scope();
        classified.map(|decls| {
            let arguments = ParamDecl::argument_decls(&decls);
            decls
                .iter()
                .map(|decl| {
                    let scope: &[ParamDecl] = if decl.is_origin() { &decls } else { &arguments };
                    decl.bind_references(&[scope])
                })
                .collect()
        })
    }

    fn classify_params_in_scope(
        &self,
        owner: &str,
        tps: &[mojito_ast::ast::TypeParam],
        enclosing: usize,
    ) -> Result<Vec<ParamDecl>, TypeError> {
        let mut decls = Vec::new();
        let mut seen = HashSet::new();
        // A binder is owned by the template and numbered by its classified
        // slot; every reference to it carries this identity.
        let binder_owner = binder_owner(owner);
        let binder_id = |slot: usize| ParamId::new(&binder_owner, slot);
        for (index, tp) in tps.iter().enumerate() {
            {
                // The list's own level is the innermost open one; a value or
                // pack level past it is dead ([`Self::pop_param_scope`]).
                let mut scopes = self.param_scopes.borrow_mut();
                let level = scopes.types.len().saturating_sub(1);
                if let Some(scope) = scopes.values.get_mut(level) {
                    *scope = value_scope(&decls);
                }
                if let Some(scope) = scopes.packs.get_mut(level) {
                    *scope = pack_scope(&decls);
                }
                if let Some(scope) = scopes.types.last_mut() {
                    *scope = type_scope(&decls);
                }
            }
            if !seen.insert(tp.name.clone()) {
                return Err(TypeError::Redeclaration(tp.name.clone()));
            }
            if let Some(error) = inferred_dependency_error(tp, &tps[index + 1..]) {
                return Err(self
                    .unsynthesized_list_error(owner, tps, index, enclosing)
                    .unwrap_or(error));
            }
            // An origin binder is a value parameter whose type resolves to
            // `std.origin`'s `Origin`, as upstream resolves its annotation,
            // declared in place; the infer-only `Bool` binding a sibling
            // origin's `mut=` is an ordinary scalar value binder below.
            // Instances and calls infer both from places rather than binding
            // them by position ([`ParamDecl::is_argument_binder`]).
            let outer = self.classifying_param_decls.replace(decls.clone());
            let origin = self.origin_binder_decl(tp, enclosing + index, binder_id(decls.len()));
            self.classifying_param_decls.replace(outer);
            if let Some(origin) = origin? {
                decls.push(origin);
                continue;
            }
            if let Some(value_type) = &tp.value_type {
                // The type reads the siblings classified so far: an origin
                // binder's `mut=` decides a `Span[T, o]` slot in place.
                let outer = self.classifying_param_decls.replace(decls.clone());
                let ty = self.ty_from_anno(value_type);
                self.classifying_param_decls.replace(outer);
                let decl = self.value_param_decl(tp, binder_id(decls.len()), ty?)?;
                self.push_value_param(&mut decls, decl);
                continue;
            }
            // The removed `SIMDSize` width spelling (upstream hard removal,
            // 2026-08) gets a targeted migration diagnostic.
            if tp.lone_bound() == Some("SIMDSize") {
                return Err(TypeError::Unsupported(
                    "'SIMDSize' was removed; use 'SIMDLength'".to_string(),
                ));
            }
            // A lone bound that names a scalar type marks a value parameter.
            if let Some(only) = tp.lone_bound()
                && let Some(vty) = scalar_type_name(only)
            {
                if !(vty.is_int()
                    || vty.is_uint()
                    || vty.is_float64()
                    || vty.is_bool()
                    || vty.is_string_literal())
                {
                    return Err(TypeError::BadValueParamType {
                        name: tp.name.clone(),
                        ty: only.to_string(),
                    });
                }
                let decl = self.value_param_decl(tp, binder_id(decls.len()), vty)?;
                self.push_value_param(&mut decls, decl);
                continue;
            }
            // A lone bound naming a registered struct is a struct-typed
            // value parameter (`[e: Extent]`, `[w: SIMDLength]`).
            if let Some(only) = tp.lone_bound()
                && self.structs.contains_key(only)
            {
                let ty = TyKind::Struct(SymbolRef::new(only), Vec::new());
                let decl = self.value_param_decl(tp, binder_id(decls.len()), ty.into())?;
                self.push_value_param(&mut decls, decl);
                continue;
            }
            // A lone bound naming an alias of a generator type (`G: Gen` over
            // `comptime Gen = __generator_type[Idx: Int] Int`) is a value
            // parameter of that type.
            if let Some(only) = tp.lone_bound()
                && let Some(ty) = self.generator_type_alias(only)
            {
                let decl = self.value_param_decl(tp, binder_id(decls.len()), ty)?;
                self.push_value_param(&mut decls, decl);
                continue;
            }
            // A lone bound naming an earlier type binder of this list is a
            // value parameter of that type (`[T: AnyType, //, v: T]`): the
            // list is a telescope, each binder in scope for the ones after it.
            if let Some(only) = tp.lone_bound()
                && let Some(ty) = sibling_type_binder(&decls, only)
            {
                let decl = self.value_param_decl(tp, binder_id(decls.len()), ty)?;
                self.push_value_param(&mut decls, decl);
                continue;
            }
            // Any other lone annotation is resolved like any type expression,
            // as upstream's `emitExprType` resolves it: a trait makes a type
            // parameter, and a type (`Int16`, an alias of `Int`) a value
            // parameter of that type.
            if let Some(ty) = self.value_binder_type(tp, &decls) {
                let decl = self.value_param_decl(tp, binder_id(decls.len()), ty)?;
                self.push_value_param(&mut decls, decl);
                continue;
            }
            // A bound naming an earlier trait-valued binder (`T: Tr`, `T: Tr
            // & Hashable` over `Tr: type_of(Copyable)`) is upstream's
            // symbolic `ParamType`: the body sees the binder's declared
            // bound beside the other traits, and each use site checks the
            // trait the binder receives.
            let trait_param = tp
                .bound_names()
                .find_map(|bound| self.trait_binder(&decls, bound));
            let mut trait_bounds = trait_param
                .as_ref()
                .map_or_default(|(_, declared)| declared.clone());
            for (position, member) in tp.bounds.iter().enumerate() {
                let ExprKind::Identifier(bound) = &member.kind else {
                    return Err(self.composition_member_error(&tp.bounds[..position], member));
                };
                if trait_param
                    .as_ref()
                    .is_some_and(|(binder, _)| *binder.name == **bound)
                {
                    continue;
                }
                // A trait constant (`T: MyTr` over `comptime MyTr =
                // Copyable & Movable`) bounds by the traits it binds, as
                // upstream evaluates a bound to its trait value.
                let traits = self.trait_constant(bound).map_or_else(
                    || self.check_trait_name(bound).map(|()| vec![bound.clone()]),
                    |constant| Ok(constant.traits),
                )?;
                for bound in traits {
                    if !trait_bounds.contains(&bound) {
                        trait_bounds.push(bound);
                    }
                }
            }
            if let Some((binder, _)) = &trait_param {
                self.trait_bounded_binders
                    .borrow_mut()
                    .insert(binder_id(decls.len()), binder.clone());
            }
            // A type pack's `TypeList` lists the trait-valued binder
            // bounding it (`*Ts: Tr`), else the trait its bounds compose.
            let trait_value = trait_param
                .as_ref()
                .and_then(|(binder, _)| value_scope(&decls).remove(&*binder.name))
                .map_or_else(
                    || TyArg::pack_trait(self.canonical_trait_set(&trait_bounds)),
                    TyArg::expr,
                );
            let decl = ParamDecl::Type {
                id: binder_id(decls.len()),
                name: tp.name.clone(),
                bounds: trait_bounds,
                trait_param: trait_param.map(|(binder, _)| binder),
                callable_bound: None,
                // A callable RHS is initially represented by this temporary
                // type declaration, but its default is a function value rather
                // than a type. Compile it only after the callable contract has
                // been lowered below.
                default: if tp.callable_bound.is_some() {
                    None
                } else {
                    tp.default
                        .as_ref()
                        .map(|value| self.type_default_from_expr(value))
                        .transpose()?
                },
                infer_only: tp.infer_only,
                keyword_only: tp.keyword_only,
                variadic: tp.name.starts_with('*'),
                constraints: Vec::new(),
            };
            // A callable pack is declared once its contract is lowered.
            if tp.callable_bound.is_some() {
                decls.push(decl);
            } else {
                self.push_param(&mut decls, decl, &trait_value);
            }
        }

        // Callable constraints may depend on any type parameter in this list
        // (`F: def(T) -> T`), so lower them only after the complete preliminary
        // parameter scope exists. An explicit `thin` spelling is instead a
        // compile-time callable-value parameter in current Mojo.
        self.push_param_scope(&decls);
        let result = (|| {
            for source in tps {
                let Some(callable) = &source.callable_bound else {
                    continue;
                };
                let ExprKind::FunctionType(callable) = &callable.kind else {
                    return Err(TypeError::InvariantViolation(
                        "retained callable parameter bound is not a function type".to_string(),
                    ));
                };
                let checked = self.lower_anonymous_callable_type(
                    &format!("$callable:{binder_owner}:{}", source.name),
                    callable,
                    tps,
                )?;
                let Some(index) = decls.iter().position(|decl| decl.name() == source.name) else {
                    return Err(TypeError::InvariantViolation(format!(
                        "callable constraint parameter '{}' was not classified",
                        source.name
                    )));
                };
                let ParamDecl::Type {
                    constraints,
                    infer_only,
                    variadic,
                    ..
                } = &decls[index]
                else {
                    return Err(TypeError::InvariantViolation(
                        "callable constraint was classified as a value parameter".to_string(),
                    ));
                };
                let constraints = constraints.clone();
                let infer_only = *infer_only;
                let variadic = *variadic;
                if callable.thin {
                    let callable_default = source
                        .default
                        .as_ref()
                        .map(|default| {
                            self.compile_callable_default(default, &checked, &decls[..index])
                        })
                        .transpose()?;
                    let decl = ParamDecl::Value {
                        id: binder_id(index),
                        name: source.name.clone(),
                        ty: checked,
                        default: None,
                        callable_default,
                        infer_only,
                        keyword_only: source.keyword_only,
                        variadic,
                        constraints,
                    };
                    if variadic {
                        decls.remove(index);
                        let moved = ParamDecl::insert_value_pack(&mut decls, index, decl);
                        self.move_trait_bounded_binders(moved);
                    } else {
                        decls[index] = decl;
                    }
                } else {
                    let ParamDecl::Type {
                        callable_bound,
                        bounds,
                        ..
                    } = &mut decls[index]
                    else {
                        unreachable!("callable type parameter changed classification")
                    };
                    *callable_bound = Some(checked);
                    let trait_value = TyArg::pack_trait(self.canonical_trait_set(bounds));
                    if variadic {
                        if index + 1 != decls.len() {
                            return Err(TypeError::Unsupported(format!(
                                "a callable type pack '{}' before another parameter",
                                source.name
                            )));
                        }
                        if let Some(decl) = decls.pop() {
                            self.push_param(&mut decls, decl, &trait_value);
                        }
                    }
                }
            }
            Ok(decls)
        })();
        self.pop_param_scope();
        result
    }

    /// The error the list `tps` reports, as upstream declares it, before
    /// implicit binder `tps[index]` reads an explicit sibling: upstream
    /// synthesizes an implicit binder (`$_mlir_origin_o`) only once the
    /// type of the binder that introduces it (`o: Origin[mut=m]`) resolves,
    /// so the list through that binder, every implicit binder it has not
    /// synthesized left out, reports its own errors (a `mut=` reading an
    /// `Int`) first. `None` for a binder the list spells, or when that list
    /// classifies.
    fn unsynthesized_list_error(
        &self,
        owner: &str,
        tps: &[mojito_ast::ast::TypeParam],
        index: usize,
        enclosing: usize,
    ) -> Option<TypeError> {
        let tp = &tps[index];
        if !tp.name.starts_with('$') {
            return None;
        }
        let introducer = tps[index + 1..]
            .iter()
            .position(|sibling| type_param_reads(sibling).contains(&tp.name))?;
        let declared = &tps[..=index + 1 + introducer];
        let unsynthesized: Vec<&str> = declared
            .iter()
            .enumerate()
            .filter(|(at, binder)| {
                binder.name.starts_with('$')
                    && inferred_dependency_error(binder, &declared[at + 1..]).is_some()
            })
            .map(|(_, binder)| binder.name.as_str())
            .collect();
        let list: Vec<_> = declared
            .iter()
            .filter(|binder| !unsynthesized.contains(&binder.name.as_str()))
            .map(|binder| without_binder_arguments(binder, &unsynthesized))
            .collect();
        self.classify_param_list_after(owner, &list, enclosing)
            .err()
    }

    /// The error for a bound composition member that is no trait name,
    /// after the members `before` it: the left operand's missing `__and__`,
    /// as upstream evaluates the composition left to right.
    fn composition_member_error(&self, before: &[Expr], member: &Expr) -> TypeError {
        let left = if before.is_empty() {
            match self.ty_from_anno(member) {
                Ok(ty) => format!("AnyStruct[{ty}]"),
                Err(error) => return error,
            }
        } else {
            let names: Vec<&str> = before
                .iter()
                .filter_map(|member| match &member.kind {
                    ExprKind::Identifier(name) => Some(name.as_str()),
                    _ => None,
                })
                .collect();
            format!("AnyTrait[{}]", names.join(" & "))
        };
        TypeError::MatchPattern(format!("'{left}' does not implement the '__and__' method"))
    }

    /// The generator type an unparameterized alias names (`comptime Gen =
    /// __generator_type[Idx: Int] Int`). `None` for any other name.
    fn generator_type_alias(&self, name: &str) -> Option<Ty> {
        let alias = self.comptime_aliases.get(name)?;
        match &alias.body {
            AliasBody::Type(ty)
                if alias.decls.is_empty() && matches!(ty.kind(), TyKind::Generator(_)) =>
            {
                Some(ty.clone())
            }
            _ => None,
        }
    }

    /// The type `tp`'s lone annotation denotes when it names neither a
    /// trait nor a trait-valued binder among `earlier`: the value type of a
    /// value parameter. `None` when it names a trait or resolves to no type.
    fn value_binder_type(
        &self,
        tp: &mojito_ast::ast::TypeParam,
        earlier: &[ParamDecl],
    ) -> Option<Ty> {
        let only = tp.lone_bound()?;
        if self.check_trait_name(only).is_ok()
            || tp.callable_bound.is_some()
            || self.trait_binder(earlier, only).is_some()
        {
            return None;
        }
        self.emit_expr_type(tp.bounds.first()?)
            .ok()
            .filter(|ty| !matches!(ty.kind(), TyKind::Trait(_) | TyKind::AnyTrait(_)))
    }

    /// The origin binder `tp`, numbered `index` (its slot in its source
    /// list, past any enclosing binders), declares at the identity `id`: a
    /// binder whose annotation resolves to `std.origin`'s `Origin` (`o:
    /// Origin[mut=m]`, `o: ImmOrigin`, `o: O[True]`), with the mutability
    /// its `mut` argument fixes or names, or an `OriginSet` one. `None` for
    /// any other parameter, a trait-bounded one included. A `mut` argument
    /// whose value is not a `Bool` (`n: Int, o: Origin[mut=n]`) is an
    /// error, as upstream's binding of `Origin`'s `mut` parameter rejects
    /// it.
    pub(super) fn origin_binder_decl(
        &self,
        tp: &mojito_ast::ast::TypeParam,
        index: usize,
        id: ParamId,
    ) -> Result<Option<ParamDecl>, TypeError> {
        if tp.callable_bound.is_some() || tp.name.starts_with('*') {
            return Ok(None);
        }
        let mutability = match tp.lone_bound() {
            Some(only) if self.check_trait_name(only).is_ok() => {
                return Ok(None);
            }
            _ => {
                let Some(binder) = self.origin_annotation_mutability(tp)? else {
                    return Ok(None);
                };
                binder
            }
        };
        // An origin binder holds no default to bind it where a call infers
        // none (`o: ImmOrigin = ImmAnyOrigin`), as upstream's does.
        if tp.default.is_some() {
            return Err(TypeError::Unsupported(format!(
                "a default for origin parameter '{}'",
                tp.name
            )));
        }
        let (mutability, lit, mlir_origin) = match mutability {
            OriginBinderType::Origin(mutability, mlir_origin) => (mutability, false, mlir_origin),
            OriginBinderType::Lit(mutability) => (mutability, true, None),
        };
        Ok(Some(ParamDecl::Origin {
            id,
            name: tp.name.clone(),
            origin: mojito_types::origin::OriginParamId(u32::try_from(index).unwrap_or(u32::MAX)),
            mutability,
            infer_only: tp.infer_only,
            keyword_only: tp.keyword_only,
            lit,
            mlir_origin,
        }))
    }

    /// The origin binder type `annotation` resolves to: the library
    /// `Origin` struct, its `mut` argument fixed, naming a binder, or left
    /// unbound (`o: Origin`, `o: Origin[mut=_]`), as upstream's partial
    /// `#kgen.bind_params` leaves it, with the raw binder its `_mlir_origin`
    /// argument names (`Origin[mut=m, _mlir_origin=r]`, an alias-typed
    /// binder's implicit `$_mlir_origin_o`), or the raw `!lit.origin<m>` attribute
    /// (`_mlir_origin: _LitOriginTypeOfMut[mut]`); `None` when it
    /// resolves to another type or to none. A `mut` argument of another
    /// type than `Bool` is the binding's type mismatch.
    fn origin_annotation_mutability(
        &self,
        tp: &mojito_ast::ast::TypeParam,
    ) -> Result<Option<OriginBinderType>, TypeError> {
        let Some(resolved) = self.binder_annotation_type(tp) else {
            return Ok(None);
        };
        let (mutability, mlir_origin) = match resolved {
            Ok(ty) => {
                let (name, args) = match ty.kind() {
                    TyKind::Struct(name, args) => (name, args),
                    TyKind::LitOrigin(LitOriginMut::Known(fixed)) => {
                        return Ok(Some(OriginBinderType::Lit(OriginMutability::Fixed(*fixed))));
                    }
                    TyKind::LitOriginSet => {
                        return Ok(Some(OriginBinderType::Origin(OriginMutability::Set, None)));
                    }
                    TyKind::LitOrigin(LitOriginMut::Expr(mutability)) => {
                        return Ok(mutability.as_decl_ref().map(|binder| {
                            OriginBinderType::Lit(OriginMutability::Binder(ParamRef::unbound(
                                &binder.name,
                            )))
                        }));
                    }
                    _ => return Ok(None),
                };
                if !self.is_library_origin(name) {
                    return Ok(None);
                }
                let mlir_origin =
                    self.origin_struct_slot("_mlir_origin")
                        .and_then(|slot| match args.get(slot) {
                            Some(TyArg::Origin(mojito_types::origin::Origin::Param(raw), ..)) => {
                                Some(*raw)
                            }
                            _ => None,
                        });
                (
                    self.origin_struct_slot("mut")
                        .and_then(|slot| args.get(slot))
                        .cloned(),
                    mlir_origin,
                )
            }
            Err(error) => {
                let Some(args) = self.origin_application(tp) else {
                    return Ok(None);
                };
                // A `mut` argument of another type than `Bool`, or any
                // argument but `mut=` (a positional one, which the
                // infer-only `mut` refuses), is the binding's error. A bare
                // `Origin`, or a `mut=` naming a binder this scope does not
                // hold (an enclosing declaration's, read after it closed),
                // leaves the mutability symbolic: the type is still `Origin`.
                let only_mut = match &*args {
                    [] => true,
                    [mojito_ast::ast::ParamArg::Named { name, .. }] => name == "mut",
                    _ => false,
                };
                if !only_mut || matches!(error, TypeError::TypeMismatch { .. }) {
                    return Err(error);
                }
                return Ok(Some(OriginBinderType::Origin(
                    origin_mut_argument(&args),
                    None,
                )));
            }
        };
        let fixed = mutability.as_ref().and_then(TyArg::as_bool);
        let read = mutability
            .as_ref()
            .and_then(TyArg::as_residual)
            .and_then(ParamExpr::as_decl_ref);
        let mutability = match (fixed, read) {
            (Some(fixed), _) => OriginMutability::Fixed(fixed),
            (None, Some(binder)) => {
                // A sibling binder is named by its spelling while its list is
                // classified; an enclosing struct's binder keeps its identity.
                let enclosing = self
                    .self_struct_params()
                    .is_some_and(|params| params.iter().any(|decl| *decl.id() == binder.id));
                OriginMutability::Binder(if enclosing {
                    binder.clone()
                } else {
                    ParamRef::unbound(&binder.name)
                })
            }
            // A mutability left to inference, spelled as upstream spells an
            // unbound parameter.
            _ => OriginMutability::Binder(ParamRef::unbound("_")),
        };
        Ok(Some(OriginBinderType::Origin(mutability, mlir_origin)))
    }

    /// The type a binder's annotation denotes: its value type, else its
    /// lone bound. `None` for several bounds.
    fn binder_annotation_type(
        &self,
        tp: &mojito_ast::ast::TypeParam,
    ) -> Option<Result<Ty, TypeError>> {
        if let Some(value_type) = &tp.value_type {
            return Some(self.emit_expr_type(value_type));
        }
        tp.lone_bound()?;
        Some(self.emit_expr_type(tp.bounds.first()?))
    }

    /// The bracket arguments of the library `Origin` application a binder's
    /// declared type spells: its value type (`o: Origin[mut=m]`, a bare
    /// `o: Origin`), else its lone bound. `None` for any other type.
    fn origin_application<'a>(
        &self,
        tp: &'a mojito_ast::ast::TypeParam,
    ) -> Option<Cow<'a, [mojito_ast::ast::ParamArg]>> {
        let (name, args) = match &tp.value_type {
            Some(value_type) => match &value_type.kind {
                ExprKind::Identifier(name) if !value_type.is_sentinel() => {
                    (name.as_str(), Cow::Borrowed(&[][..]))
                }
                _ => value_type.bracket_application()?,
            },
            None => (tp.lone_bound()?, Cow::Borrowed(&[][..])),
        };
        self.is_library_origin(name).then_some(args)
    }

    /// The slot of the library `Origin`'s binder `name` (`mut`,
    /// `_mlir_origin`) in its declared list.
    fn origin_struct_slot(&self, name: &str) -> Option<usize> {
        self.library_origin()
            .and_then(|info| info.params.iter().position(|decl| decl.name() == name))
    }

    /// Whether the struct `name` names is `std.origin`'s `Origin`.
    pub(in crate::checker) fn is_library_origin(&self, name: &str) -> bool {
        name == LangItem::Origin.linked() && self.library_origin().is_some()
    }

    /// The declaration of `std.origin`'s `Origin`, when the program links it.
    pub(in crate::checker) fn library_origin(&self) -> Option<&StructInfo> {
        self.structs
            .get(LangItem::Origin.linked())
            .filter(|info| info.module == LangItem::Origin.module())
    }

    /// The trait-valued binder `name` names where a list being classified
    /// reads it, with its declared trait set: an earlier sibling, else an
    /// enclosing declaration's binder in scope, as a generator type's own
    /// binder is bounded by the signature's (`F: type_of(AnyType), G:
    /// __generator_type[From: F] AnyType`).
    fn trait_binder(&self, earlier: &[ParamDecl], name: &str) -> Option<(ParamRef, Vec<String>)> {
        sibling_trait_binder(earlier, name).or_else(|| {
            if earlier.iter().any(|decl| decl.name() == name) {
                return None;
            }
            let parameter = self.trait_valued_binder(name)?;
            let Some(TyKind::AnyTrait(bound)) = parameter.meta().as_value().map(Ty::kind) else {
                return None;
            };
            Some((parameter.as_decl_ref()?.clone(), bound.clone()))
        })
    }

    /// The value declaration `tp` classifies to once its type is `ty`.
    fn value_param_decl(
        &self,
        tp: &mojito_ast::ast::TypeParam,
        id: ParamId,
        ty: Ty,
    ) -> Result<ParamDecl, TypeError> {
        let default = match (&tp.default, ty.kind()) {
            (Some(expr), TyKind::AnyTrait(bound)) => {
                Some(self.trait_param_default(tp, &id, bound, expr)?)
            }
            // A default that calls a function or constructs a struct
            // (`e: Extent = Extent(2, 3)`) is that application, and one a
            // struct's `@implicit` constructor converts (`w: W = 3`) is
            // that constructor's.
            (default, _) => default
                .as_ref()
                .map(|expr| {
                    let _lifting = self.lifting_position();
                    // A leading-dot default (`d: DType = .int64`) names a
                    // member of the parameter's declared type.
                    let rooted = super::inference::contextual_root_span(expr)
                        .map(|_| {
                            super::inference::contextual_parameter_base(&ty, expr).map(|base| {
                                super::inference::with_contextual_root(
                                    expr,
                                    &ExprKind::Identifier(base),
                                )
                            })
                        })
                        .transpose()?;
                    let expr = rooted.as_ref().unwrap_or(expr);
                    let compiled = self.compile_dependent_ct_expr(expr)?;
                    Ok::<_, TypeError>(
                        self.converted_parameter_value(expr, &compiled, &ty)
                            .unwrap_or(compiled),
                    )
                })
                .transpose()?,
        };
        Ok(ParamDecl::Value {
            id,
            name: tp.name.clone(),
            ty,
            default,
            callable_default: None,
            infer_only: tp.infer_only,
            keyword_only: tp.keyword_only,
            variadic: tp.name.starts_with('*'),
            constraints: Vec::new(),
        })
    }

    /// Declare the value binder `decl` after `decls`: a pack (`*vs: T`) as
    /// its implicit list binder and its visible `ParameterList` binder
    /// ([`ParamDecl::push_value_pack`]).
    fn push_value_param(&self, decls: &mut Vec<ParamDecl>, decl: ParamDecl) {
        let unbounded = TyArg::pack_trait(Vec::new());
        self.push_param(decls, decl, &unbounded);
    }

    /// Declare the binder `decl` after `decls`: a value pack (`*vs: T`) as
    /// its implicit list binder and its visible `ParameterList` binder
    /// ([`ParamDecl::push_value_pack`]), a type pack (`*Ts: Tr`) as its
    /// implicit list binder and its visible `TypeList` binder over
    /// `trait_value` ([`ParamDecl::push_type_pack`]), each binder it moves
    /// up a slot moved in the trait-bounded binders too.
    fn push_param(&self, decls: &mut Vec<ParamDecl>, decl: ParamDecl, trait_value: &TyArg) {
        let moved = match decl {
            ParamDecl::Value { variadic: true, .. } => ParamDecl::push_value_pack(decls, decl),
            ParamDecl::Type { variadic: true, .. } => {
                ParamDecl::push_type_pack(decls, decl, trait_value)
            }
            decl => {
                decls.push(decl);
                return;
            }
        };
        self.move_trait_bounded_binders(moved);
    }

    /// Move each binder a pack declaration moved up a slot (`moved`, old
    /// identity with new) in the trait-bounded binders too.
    fn move_trait_bounded_binders(&self, moved: Vec<(ParamId, ParamId)>) {
        let moved: HashMap<ParamId, ParamId> = moved.into_iter().collect();
        if moved.is_empty() {
            return;
        }
        let mut binders = self.trait_bounded_binders.borrow_mut();
        *binders = std::mem::take(&mut *binders)
            .into_iter()
            .map(|(binder, mut bound)| {
                if let Some(id) = moved.get(&bound.id) {
                    bound.id = id.clone();
                }
                (moved.get(&binder).cloned().unwrap_or(binder), bound)
            })
            .collect();
    }

    /// The default of a trait-valued parameter (`Tr: type_of(AnyType) =
    /// Copyable`): a trait or a composition its bound accepts.
    fn trait_param_default(
        &self,
        tp: &mojito_ast::ast::TypeParam,
        id: &ParamId,
        bound: &[String],
        expr: &Expr,
    ) -> Result<ParamExpr, TypeError> {
        let expected = TyKind::AnyTrait(bound.to_vec());
        let mismatch = |found: String| TypeError::ParamValueType {
            callee: mojito_symbol::symbol::declaration_owner_name(&id.owner)
                .unwrap_or(&id.owner)
                .to_string(),
            param: tp.name.clone(),
            expected: expected.to_string(),
            found,
        };
        let Some(value) = self.trait_value(expr) else {
            let value = self.compile_dependent_ct_expr(expr)?;
            return Err(mismatch(value.meta().to_string()));
        };
        let value = value?;
        if !self.traits_satisfy(&value.ty, bound) {
            return Err(mismatch(TyKind::AnyTrait(value.ty).to_string()));
        }
        self.param_context
            .constant_as(CtValue::Trait(value.traits), &expected.into())
            .map_err(param_error)
    }

    /// Lower a callable contract with its own `def[...]` binders, declared
    /// under `owner`, which names this contract alone, so no two contracts'
    /// binders share an identity. The anonymous scope is nested inside the
    /// surrounding declaration's scope, so alpha-renamed binders retain their
    /// own identity while a signature may still depend on an outer type. Its
    /// `GenericFuncTy::decls` is the whole declared list, origin binders in
    /// place, as a named def's is; with only origin binders it stays a
    /// non-generic `Func`.
    pub(super) fn lower_anonymous_callable_type(
        &self,
        owner: &str,
        callable: &mojito_ast::ast::FunctionTypeExpr,
        outer_type_params: &[mojito_ast::ast::TypeParam],
    ) -> Result<Ty, TypeError> {
        let type_params = &callable.type_params;
        let where_clauses = &callable.where_clauses;
        let mut decls = self.classify_param_list(owner, type_params)?;
        // A trailing `where` clause constrains the contract's own `def[...]`
        // parameters; with none declared there is nothing to constrain.
        if !where_clauses.is_empty() && ParamDecl::argument_binders(&decls).next().is_none() {
            return Err(TypeError::Unsupported(
                "a function-type 'where' clause requires a def[...] parameter list".to_string(),
            ));
        }
        self.push_param_scope(&ParamDecl::argument_view(&decls));
        // Own declarations come first so any own Origin/OriginSet indexes
        // have the same source-relative positions they do on a named generic
        // def. The appended outer origin binders, numbered past them, are
        // only a lookup context.
        let context: Vec<ParamDecl> = decls
            .iter()
            .cloned()
            .chain((0..outer_type_params.len()).filter_map(|index| {
                let mut decl = self.origin_binder_at(outer_type_params, index)?;
                if let ParamDecl::Origin {
                    origin,
                    mlir_origin,
                    ..
                } = &mut decl
                {
                    let shifted = |slot: u32| {
                        mojito_types::origin::OriginParamId(
                            u32::try_from(type_params.len())
                                .ok()
                                .and_then(|own| own.checked_add(slot))
                                .unwrap_or(u32::MAX),
                        )
                    };
                    *origin = shifted(u32::try_from(index).unwrap_or(u32::MAX));
                    if let Some(raw) = mlir_origin {
                        *raw = shifted(raw.0);
                    }
                }
                Some(decl)
            }))
            .collect();
        self.callable_type_params
            .borrow_mut()
            .push(type_params.clone());
        let checked = self.function_signature_type(callable, &context);
        self.callable_type_params.borrow_mut().pop();
        // Compile the clauses inside the pushed scope so the contract's own
        // binders resolve, exactly like a named def's trailing clauses.
        let compiled: Result<Vec<_>, TypeError> = where_clauses
            .iter()
            .map(|condition| self.compile_where_clause(condition))
            .collect();
        self.pop_param_scope();
        let checked = checked?;
        for constraint in compiled? {
            ParamDecl::clause_constraints(&mut decls)
                .ok_or_else(|| {
                    TypeError::Unsupported(
                        "a function-type 'where' clause requires a def[...] parameter list"
                            .to_string(),
                    )
                })?
                .push(constraint);
        }

        // Any declared list makes the type a generator over it, as
        // upstream's is, origin binders alone included.
        if decls.is_empty() {
            return Ok(checked);
        }
        let TyKind::Func(func) = checked.kind() else {
            return Err(TypeError::InvariantViolation(
                "anonymous callable signature did not lower to a function type".to_string(),
            ));
        };
        Ok(TyKind::GenericFunc(Box::new(GenericFuncTy {
            decls,
            func: (**func).clone(),
        }))
        .into())
    }

    pub(super) fn type_default_from_expr(&self, value: &Expr) -> Result<Ty, TypeError> {
        match &value.kind {
            ExprKind::Identifier(name) => {
                if let Some(ty) = scalar_type_name(name) {
                    Ok(ty)
                } else {
                    self.emit_expr_type(value)
                }
            }
            ExprKind::FunctionType(_) | ExprKind::GeneratorType { .. } => self.type_value(value),
            _ if let Some((name, args)) = self.parameter_application(value) => {
                let (ty, attributes) = self.applied_type(name, &args)?;
                self.record_declared_attributes(value.source_span(), &attributes);
                Ok(ty)
            }
            _ => Err(TypeError::TypeMismatch {
                expected: "a type".to_string(),
                found: "a value".to_string(),
                context: "type parameter default".to_string(),
            }),
        }
    }

    pub(super) fn compile_callable_default(
        &self,
        expression: &Expr,
        expected: &Ty,
        earlier: &[ParamDecl],
    ) -> Result<CallableDefault, TypeError> {
        if let ExprKind::IfExpr {
            cond,
            then_branch,
            else_branch,
        } = &expression.kind
        {
            let condition = self.compile_dependent_ct_expr(cond)?;
            if let ExprKind::Identifier(name) = &cond.kind {
                let is_bool_parameter = earlier.iter().any(|declaration| {
                    matches!(declaration,
                        ParamDecl::Value { name: parameter, ty, .. }
                            if parameter == name && ty.is_bool())
                });
                if !is_bool_parameter && !self.comptimes.contains_key(name) {
                    return Err(TypeError::TypeMismatch {
                        expected: Ty::bool().to_string(),
                        found: format!("compile-time parameter '{name}'"),
                        context: "callable default condition".to_string(),
                    });
                }
            }
            return Ok(CallableDefault::If {
                condition,
                then_value: Box::new(self.compile_callable_default(
                    then_branch,
                    expected,
                    earlier,
                )?),
                else_value: Box::new(self.compile_callable_default(
                    else_branch,
                    expected,
                    earlier,
                )?),
            });
        }

        if let ExprKind::Identifier(name) = &expression.kind
            && let Some(ParamDecl::Value { ty, .. }) = earlier
                .iter()
                .find(|declaration| declaration.name() == name)
        {
            if !self.value_coerces(ty, expected) {
                return Err(TypeError::TypeMismatch {
                    expected: expected.to_string(),
                    found: ty.to_string(),
                    context: format!("default for callable parameter '{name}'"),
                });
            }
            return Ok(CallableDefault::Parameter(ParamRef::unbound(name)));
        }

        let Some(name) = (match &expression.kind {
            ExprKind::Identifier(name) => Some(name.as_str()),
            _ => expression.bracket_application().map(|(name, _)| name),
        }) else {
            return Err(TypeError::Unsupported(
                "a callable default must be a function, an earlier callable parameter, or a conditional of those values"
                    .to_string(),
            ));
        };
        let (actual, symbol) = self
            .callable_value_symbol(expression, expected)?
            .ok_or_else(|| TypeError::NotCallable {
                name: name.to_string(),
                ty: self
                    .lookup(name)
                    .map_or_else(|| "undefined".to_string(), ToString::to_string),
            })?;
        // A parametric function is a value of a generic function type only,
        // its own binders left open.
        let unbound = matches!(expected.kind(), TyKind::Func(_))
            && super::is_unbound_parametric_function(&actual);
        if unbound || !self.value_coerces(&actual, expected) {
            return Err(TypeError::TypeMismatch {
                expected: expected.to_string(),
                found: actual.to_string(),
                context: "callable parameter default".to_string(),
            });
        }
        Ok(CallableDefault::Symbol(symbol))
    }

    /// The type and symbol of the function `expression` names as a value at
    /// the callable type `expected`, generic or not — upstream's `#kgen.func.symbol` of a
    /// callable parameter's argument or default: a function, an overload
    /// resolved against `expected`, or an explicit specialization (`f[Int]`,
    /// `twice[4]`) with the arguments its bracket bound. `None` when it
    /// names no function: a local, a binder, or any other expression.
    pub(super) fn callable_value_symbol(
        &self,
        expression: &Expr,
        expected: &Ty,
    ) -> Result<Option<(Ty, FuncSymbolRef)>, TypeError> {
        let (name, arguments) = match &expression.kind {
            ExprKind::Identifier(name) => (name.as_str(), std::borrow::Cow::Borrowed(&[][..])),
            ExprKind::Member { object, field } => {
                return self.static_value_symbol(expression, (object, field), &[], expected);
            }
            _ => match self.parameter_application(expression) {
                Some(application) => application,
                None => {
                    return match self.static_method_bracket(expression) {
                        Some(bracket) => self.static_value_symbol(
                            expression,
                            (bracket.receiver, bracket.method),
                            &bracket.arguments,
                            expected,
                        ),
                        None => Ok(None),
                    };
                }
            },
        };
        // A module constant folded to a function's symbol (`comptime g =
        // twice[4]`) is that symbol.
        if arguments.is_empty()
            && self.binding_scope(name) == Some(0)
            && let Some(function) = self.folded_function_callee(name)
        {
            return Ok(self.lookup(name).cloned().map(|ty| (ty, function)));
        }
        if self.is_local_binding(name) || self.value_parameter_in_scope(name).is_some() {
            return Ok(None);
        }
        let Some(actual) = self.infer_specialized_callable_value(
            expression.source_span(),
            CallableValueSource::Binding(name),
            &arguments,
            Some(expected),
            true,
        )?
        else {
            return Ok(None);
        };
        let symbol = self
            .fact(&expression.source_span(), |facts| {
                facts.overload_target.as_ref()
            })
            .unwrap_or_else(|| name.to_string());
        Ok(Some((actual, self.specialization_ref(expression, symbol))))
    }

    /// The function `symbol` at the arguments the bracket `expression`
    /// bound, its recorded `GenericInstantiation`; none when it bound none.
    fn specialization_ref(&self, expression: &Expr, symbol: String) -> FuncSymbolRef {
        let arguments = self
            .fact(&expression.source_span(), |facts| {
                facts
                    .generic_instantiation
                    .as_ref()
                    .map(|instantiation| &instantiation.arguments)
            })
            .unwrap_or_default();
        FuncSymbolRef {
            symbol: SymbolRef::new(symbol),
            arguments,
        }
    }

    /// The generic signature of the module function lowered as `symbol`,
    /// one candidate of its overload set when overloaded: the generator
    /// type a `#kgen.bind_params` over its symbol binds. `None` for a
    /// non-generic function, a method, or a name a nearer binding shadows.
    fn generic_function_ty(&self, symbol: &str) -> Option<Ty> {
        let Some(mojito_symbol::symbol::OverloadFamily::Free(base)) =
            mojito_symbol::symbol::overload_family(symbol)
        else {
            return None;
        };
        if self.binding_scope(base) != Some(0) {
            return None;
        }
        let ty = self.lookup(base)?;
        match ty.kind() {
            TyKind::GenericFunc(_) if base == symbol => Some(ty.clone()),
            TyKind::Overload(candidates) => candidates
                .iter()
                .find(|candidate| {
                    candidate.as_generic_func().is_some()
                        && super::overload_support::callable_lowered_name(base, candidate)
                            .as_deref()
                            == Some(symbol)
                })
                .cloned(),
            _ => None,
        }
    }

    /// Method `m`'s `where` clauses that read none of its arguments, or
    /// those that do (`where self.dtype.is_integral()`) when
    /// `reading_arguments` holds, each compiled once in the caller's scope
    /// (its own binders open), beside its source position. A clause
    /// reading an argument compiles with the arguments in scope
    /// (`in_signature_scope`).
    pub(super) fn method_clauses(
        &self,
        m: &Method,
        reading_arguments: bool,
    ) -> Result<Vec<(usize, GenericConstraint)>, TypeError> {
        let arguments = method_arguments(m);
        m.where_clauses
            .iter()
            .enumerate()
            .filter(|(_, condition)| {
                super::comptime_validation::names_read(condition)
                    .iter()
                    .any(|name| arguments.contains(&name.as_str()))
                    == reading_arguments
            })
            .map(|(index, condition)| {
                self.compile_where_clause(condition)
                    .map(|constraint| (index, constraint))
            })
            .collect()
    }

    /// The conformance atoms method `m`'s compiled `availability` guarantees,
    /// assumed while checking its body and, in
    /// `register_struct_method_signatures`, while resolving its own signature
    /// (`-> Need[Self.T] where conforms_to(Self.T, Copyable)` on a
    /// `T: Movable` struct): every entry but a clause reading one of its
    /// arguments, which refines no binder. An entry past its spelled clauses
    /// is the conformance gating a synthesized member.
    pub(super) fn method_where_assumptions(
        &self,
        m: &Method,
        availability: &[GenericConstraint],
    ) -> Vec<ParamExpr> {
        let arguments = method_arguments(m);
        let mut facts = Vec::new();
        for (index, constraint) in availability.iter().enumerate() {
            let reads_argument = m.where_clauses.get(index).is_some_and(|condition| {
                super::comptime_validation::names_read(condition)
                    .iter()
                    .any(|name| arguments.contains(&name.as_str()))
            });
            if !reads_argument {
                self.guaranteed_facts(constraint, &mut facts);
            }
        }
        facts
    }

    /// The availability a synthesized member of struct `declaration` gains
    /// from the conformance gating it
    /// ([`mojito_ast::ast::MethodProvenance::SynthesizedDefault`]).
    pub(super) fn method_gate(
        &mut self,
        declaration: &str,
        m: &Method,
    ) -> Result<Option<GenericConstraint>, TypeError> {
        match super::comptime_validation::synthesized_gate(m) {
            Some(trait_name) => self.conformance_availability(declaration, trait_name),
            None => Ok(None),
        }
    }

    /// The callable identity the `overload_index`-th registered overload of
    /// method `declaration.method_name` commits its transfer effects under:
    /// its symbol, since same-name overloads may differ in loan behavior and
    /// a bare method key would merge them by declaration order.
    pub(super) fn method_effect_key(
        &self,
        declaration: &str,
        method_name: &str,
        overload_index: usize,
    ) -> Result<String, TypeError> {
        let signature = self
            .structs
            .get(declaration)
            .and_then(|info| info.methods.get(method_name))
            .and_then(|methods| methods.get(overload_index))
            .ok_or_else(|| {
                TypeError::InvariantViolation(format!(
                    "method signature for '{declaration}.{method_name}' is not registered"
                ))
            })?;
        Ok(selected_method_symbol(
            declaration,
            method_name,
            signature,
            self.self_instance_ty(declaration).as_ref(),
        ))
    }

    pub(super) fn check_method(
        &mut self,
        self_ty: &Ty,
        m: &Method,
        module: Option<&String>,
        declaration: &str,
        method_index: usize,
        overload_index: usize,
    ) -> Result<(), TypeError> {
        let owner = self.method_binder_owner(declaration, method_index, m);
        let availability = self
            .structs
            .get(declaration)
            .and_then(|info| info.methods.get(lifecycle_method_name(m)))
            .and_then(|methods| methods.get(overload_index))
            .map_or_default(|signature| signature.availability.clone());
        // Transfer summaries belong to the same callable identity as
        // dispatch. Same-name overloads may have different loan behavior,
        // so a bare method key would merge unrelated effects according to
        // declaration order.
        let effect_key =
            self.method_effect_key(declaration, lifecycle_method_name(m), overload_index)?;
        let default_solves = self.check_member(
            self_ty,
            m,
            (module, declaration, method_index),
            &owner,
            &availability,
            effect_key,
        )?;
        let default_solves: Vec<Option<Ty>> = m
            .params
            .iter()
            .zip(default_solves)
            .filter(|(p, _)| p.kind == mojito_ast::ast::ParamKind::Regular && !p.is_named_result())
            .map(|(_, solved)| solved)
            .collect();
        if default_solves.iter().any(Option::is_some)
            && let Some(info) = self.structs.get_mut(declaration)
        {
            info.methods
                .entry(lifecycle_method_name(m).to_string())
                .and_modify(|methods| {
                    if let Some(signature) = methods.get_mut(overload_index) {
                        signature.default_solves = default_solves;
                    }
                });
        }
        Ok(())
    }

    /// Check member `m`, the `method_index`-th of declaration `declaration`
    /// (a struct, or the trait whose default it is), its own binders owned
    /// by `owner`, under its compiled `availability`, its body committing
    /// its transfer effects under `effect_key`. Per declared parameter, the
    /// result holds the type its default solves its own binders to, which
    /// its [`AnnotationSite::MethodParamDefault`] site records.
    pub(super) fn check_member(
        &mut self,
        self_ty: &Ty,
        m: &Method,
        (module, declaration, method_index): (Option<&String>, &str, usize),
        owner: &str,
        availability: &[GenericConstraint],
        effect_key: String,
    ) -> Result<Vec<Option<Ty>>, TypeError> {
        // The body reads every value binder the method declares, an
        // origin's `mut=` binder included.
        let declared = self.classify_param_list(owner, &m.type_params)?;
        let enclosed = self.classify_param_list_after(
            owner,
            &m.type_params,
            self.enclosing_type_params.len(),
        )?;
        let decls = ParamDecl::argument_decls(&declared);
        let saved_site = self
            .method_site
            .replace((module.cloned(), declaration.to_string()));
        self.push_param_scope(&declared);
        let saved = self.enclosing_type_params.clone();
        let saved_decls = self.enclosing_param_decls.clone();
        let saved_struct_count = self.enclosing_struct_type_params.replace(saved.len());
        self.enclosing_type_params.extend(m.type_params.clone());
        self.enclosing_param_decls.extend(enclosed);
        let mut assumptions = self.method_where_assumptions(m, availability);
        assumptions.extend(self.method_propositions(availability, &decls));
        self.push_assumptions(assumptions);
        let result = (|| {
            for param in 0..m.params.len() {
                let site = mojito_checked::checked::AnnotationSite::MethodParam {
                    module: module.cloned(),
                    declaration: declaration.to_string(),
                    method: method_index,
                    param,
                };
                let ty = self
                    .declaration_types
                    .borrow()
                    .get(&site)
                    .cloned()
                    .ok_or_else(|| {
                        TypeError::InvariantViolation(format!(
                            "method parameter {} for '{}.{}' has no checked type",
                            param, declaration, m.name
                        ))
                    })?;
                // A positional variadic pack (`var *values: T`) is
                // never linear: upstream destroys its elements
                // implicitly even for a non-`Deinitable` `T`.
                let verdict = (m.params[param].kind != mojito_ast::ast::ParamKind::Variadic)
                    .then(|| self.destruction_verdict(&ty))
                    .flatten();
                self.record_declaration_verdict(site, verdict);
            }
            let default_solves = self.check_method_inner(self_ty, m, owner, effect_key)?;
            for (param, solved) in default_solves.iter().enumerate() {
                if let Some(solved) = solved {
                    self.declaration_types.borrow_mut().insert(
                        mojito_checked::checked::AnnotationSite::MethodParamDefault {
                            module: module.cloned(),
                            declaration: declaration.to_string(),
                            method: method_index,
                            param,
                        },
                        solved.clone(),
                    );
                }
            }
            Ok(default_solves)
        })();
        self.pop_assumptions();
        self.enclosing_type_params = saved;
        self.enclosing_param_decls = saved_decls;
        self.enclosing_struct_type_params.set(saved_struct_count);
        self.pop_param_scope();
        self.method_site = saved_site;
        result
    }

    pub(super) fn check_method_inner(
        &mut self,
        self_ty: &Ty,
        m: &Method,
        owner: &str,
        effect_key: String,
    ) -> Result<Vec<Option<Ty>>, TypeError> {
        check_operator_method(&m.name, m.has_self, &m.params)?;
        self.check_decorators(
            DecoratorSite::Method {
                init: m.name == "__init__",
            },
            &m.decorators,
        )?;
        let is_implicit = m
            .decorators
            .iter()
            .any(|decorator| decorator.path.len() == 1 && decorator.path[0] == "implicit");
        // The single argument is ordinarily a plain or owned (`var`) value —
        // upstream's `Optional.__init__(out self, var value: T)` — and a
        // `ref`-convention parameter with an origin clause is also accepted
        // (a view constructor — current Mojo's origin-refining implicit
        // conversion).
        let implicit_convention_ok = match &m.params.first().and_then(|p| p.convention) {
            None | Some(ArgConvention::Var) => true,
            Some(ArgConvention::Ref) => m.params.first().is_some_and(|parameter| {
                super::origins::clause_origins(
                    parameter.origin.as_deref(),
                    &self.enclosing_param_decls,
                )
                .is_some()
            }),
            Some(_) => false,
        };
        // Upstream accepts an `@implicit` initializer callable with one
        // positional argument: one required parameter whose followers all
        // default (`Error.__init__(out self, var value: String, *, depth:
        // Int = -1)`), or a lone positional collector
        // (`Error.__init__[*Ts: Writable](out self, *args: *Ts)`).
        let one_required = m.params.first().is_some_and(|first| {
            first.kind == mojito_ast::ast::ParamKind::Regular
                && first.default.is_none()
                && implicit_convention_ok
        }) && m.params[1..].iter().all(|parameter| {
            parameter.kind == mojito_ast::ast::ParamKind::Regular && parameter.default.is_some()
        });
        let collector = matches!(
            m.params.as_slice(),
            [only] if only.kind == mojito_ast::ast::ParamKind::Variadic
        );
        if is_implicit
            && (m.name != "__init__"
                || !m.has_self
                || m.self_convention != Some(ArgConvention::Out)
                || !(one_required || collector)
                || m.ret.is_some())
        {
            return Err(TypeError::Unsupported(
                "'@implicit' initializers must accept a single positional argument value"
                    .to_string(),
            ));
        }
        super::origins::validate_origin_signature(
            &self.enclosing_param_decls,
            &m.params,
            m.self_origin.as_ref(),
            self,
        )?;
        if is_legacy_bare_move_constructor(m) {
            return Err(TypeError::Unsupported(
                "the move initializer requires the consuming 'deinit' convention: write \
                 '__init__(out self, *, deinit move: Self)'; a bare 'move:' parameter is \
                 not accepted"
                    .to_string(),
            ));
        }
        // `out self` initializes the receiver: it is allowed on the **`__init__`**
        // lifecycle method (a hand-written constructor), where `self`'s fields are
        // assigned in the body. `ref self` (parametric-mutability references), and
        // `out self` on any other method, still need semantics we don't model, so
        // they stay flagged. A plain `self`, `imm self`, `mut self`, or `var
        // self` consuming method is fine.
        // `out self` initializes the receiver — allowed on the lifecycle methods
        // `__init__` (constructor), `__copyinit__` (copy), and `__moveinit__` (move),
        // whose bodies assign `self`'s fields. `ref self`, and `out self` elsewhere,
        // stay flagged.
        let is_lifecycle_init = matches!(
            m.name.as_str(),
            "__init__" | "__copyinit__" | "__moveinit__"
        );
        let out_init = matches!(m.self_convention, Some(mojito_ast::ast::ArgConvention::Out))
            && is_lifecycle_init;
        if matches!(m.self_convention, Some(mojito_ast::ast::ArgConvention::Out)) && !out_init {
            return Err(TypeError::Unsupported(
                "'out self' receiver outside a lifecycle initializer".to_string(),
            ));
        }
        let named_result = mojito_ast::ast::named_result(&m.params);
        if m.params
            .iter()
            .filter(|p| DeclaredParam::is_named_result(*p))
            .count()
            > 1
        {
            return Err(TypeError::Unsupported(
                "multiple named 'out' results".to_string(),
            ));
        }
        if named_result.is_some() && m.ret.is_some() {
            return Err(TypeError::Unsupported(
                "a function cannot declare both a named result and '->' return type".to_string(),
            ));
        }
        let ret = m.ret.as_ref();
        // The body reads each binder the method declares, its `Some[Trait]`
        // parameters' among them ([`Self::param_tys`]).
        let mut declared = self.classify_param_list(owner, &m.type_params)?;
        let ret_ty = self.in_signature_scope(m.has_self.then_some(self_ty), |this| {
            this.declare_signature_arguments(
                m.has_self
                    .then_some((m.self_convention, m.self_origin.as_deref())),
                &m.params,
            );
            let generated = this.generated_declaration.get();
            this.generated_declaration
                .set(generated || m.name.contains('$'));
            let params = this.param_tys(&m.params, owner, &mut declared);
            this.generated_declaration.set(generated);
            params?;
            match &ret {
                Some(referent) if m.ret_reference.is_some() => this.emit_expr_type(referent),
                // `$`-mangled generated methods rebind already-checked
                // annotations with origins legitimately erased.
                Some(t) if m.name.contains('$') => this.resolve_generated_return_annotation(t),
                Some(t) => this.resolve_return_annotation(t),
                None => named_result
                    .map_or_else(|| Ok(Ty::none()), |result| this.ty_from_anno(&result.ty)),
            }
        })?;
        let regular: Vec<&FnParam> = m
            .params
            .iter()
            .filter(|param| {
                param.kind == mojito_ast::ast::ParamKind::Regular && !param.is_named_result()
            })
            .collect();
        let ref_return = m
            .ret_reference
            .as_ref()
            .map(|origin| {
                self.lower_ref_sig_resolved(
                    origin,
                    &self.enclosing_param_decls,
                    &regular,
                    self.enclosing_struct_type_params.get(),
                    super::origins::pack_collector(&m.params),
                )
            })
            .transpose()?;
        // The body judges a returned reference against its own parameters,
        // each binder the contract names standing for the parameters bound
        // through it, and each interior tag over a binder reading it.
        let ref_return = match ref_return {
            Some(signature) => bind_ref_binders_with_receiver(
                lower_ref_convention_sig(
                    m.self_convention,
                    m.self_origin.as_ref(),
                    &self.enclosing_param_decls,
                    &regular,
                    self.enclosing_struct_type_params.get(),
                    self,
                )?
                .as_ref(),
                &lower_ref_param_sigs(
                    &self.enclosing_param_decls,
                    &regular,
                    self.enclosing_struct_type_params.get(),
                    self,
                )?,
                Some(&signature),
                &|_| true,
            )
            .1
            .map(|signature| self.body_interior_tags(signature, &self.enclosing_param_decls)),
            None => None,
        };
        // The parameter types name the method's own origin binders past
        // its owner's, as its signature numbers them.
        let numbered = self.classify_param_list_after(
            owner,
            &m.type_params,
            self.enclosing_struct_type_params.get(),
        )?;
        self.push_scope();
        let defaults = self
            .declare_value_parameters(&declared)
            .and_then(|()| self.check_method_defaults(m, &numbered));
        self.pop_scope();
        let default_solves = defaults?;
        self.push_scope();
        self.raising_context
            .push(self.declared_error(m.raises, m.raises_type.as_ref())?);
        // A method body is a carry site (`body_carry`): keyed by its first
        // statement, which the final re-key made unique, and named as the
        // template mechanism names it (`Owner.method`, overloads alike).
        let site = m
            .body
            .first()
            .filter(|_| self.carries_bodies())
            .map(|first| {
                let display = self.method_site.as_ref().map_or_else(
                    || effect_key.clone(),
                    |(_, owner)| format!("{owner}.{}", m.name),
                );
                (first.source_span(), display)
            });
        let carried = site
            .as_ref()
            .is_some_and(|(key, display)| self.carry_body(key, display));
        let mut result = if carried {
            Ok(())
        } else {
            let start = site.as_ref().map(|(key, _)| self.enter_body_site(key));
            let enclosing = self.lifting_owner.replace(effect_key.clone());
            // A trait member's body is nested in its trait's `_Self`, as
            // a struct method's is in its struct's binders.
            let trait_self = self
                .method_site
                .as_ref()
                .filter(|(_, declaration)| self.traits.contains_key(declaration))
                .map(|(_, declaration)| {
                    mojito_checked::declaration::TraitDeclaration::self_binder(declaration)
                });
            let binders = trait_self
                .into_iter()
                .chain(self.self_decls.iter().cloned())
                .chain(declared.iter().cloned())
                .collect();
            self.enter_nested_scope(Some(effect_key.clone()), Some(binders), &m.body);
            let checked =
                self.bind_and_check_method(self_ty, m, owner, &ret_ty, ref_return, effect_key);
            self.leave_nested_scope();
            self.lifting_owner = enclosing;
            if let (Some((key, display)), Some(start)) = (site, start) {
                self.leave_body_site(key, &display, &start);
            }
            checked
        };
        // Definite initialization (conservative, flow-insensitive first pass): an
        // `__init__` must assign every declared field somewhere in its body, so a
        // constructed value has no unset fields. Path-sensitive DI (assign exactly
        // once, before any read, on every path) is left for a later refinement.
        if result.is_ok()
            && out_init
            && let Some((sname, _)) = self_ty.kind().as_non_pointer_struct()
        {
            result = self.check_definite_init(sname, &m.name, &m.body);
        }
        self.raising_context.pop();
        self.pop_scope();
        result.map(|()| default_solves)
    }

    /// Verify an `out self` lifecycle method (`method`) assigns every declared field
    /// of `sname` (flow-insensitive: assigned *somewhere*). Reports the first missing
    /// field.
    pub(super) fn check_definite_init(
        &self,
        sname: &str,
        method: &str,
        body: &[Stmt],
    ) -> Result<(), TypeError> {
        let info = self.structs.get(sname).ok_or_else(|| {
            TypeError::InvariantViolation(format!("struct '{sname}' was not registered"))
        })?;
        for (field, _) in &info.fields {
            if !definitely_initializes_self_field(body, field, &|stmt| self.stmt_reach(stmt)) {
                return Err(TypeError::UninitializedField {
                    struct_name: sname.to_string(),
                    method: method.to_string(),
                    field: field.clone(),
                });
            }
        }
        Ok(())
    }

    pub(super) fn bind_and_check_method(
        &mut self,
        self_ty: &Ty,
        m: &Method,
        owner: &str,
        ret_ty: &Ty,
        ref_return: Option<mojito_types::origin::RefSig>,
        effect_key: String,
    ) -> Result<(), TypeError> {
        // Compile-time callable/scalar value parameters occupy named runtime
        // slots in a method body, just as they do in a generic free function.
        // Type parameters remain type-only and are available through `tparams`.
        let mut declared = self.classify_param_list(owner, &m.type_params)?;
        self.declare_value_parameters(&declared)?;
        let self_writable = ref_binding_is_writable(
            m.self_convention,
            m.self_origin.as_deref(),
            &self.enclosing_param_decls,
            self,
        );
        // An initializer's `out self` follows the arguments its refined
        // annotation may read (`origin_of(iterable)`).
        let mut param_tys = Vec::with_capacity(m.params.len());
        for (index, p) in m.params.iter().enumerate() {
            if index == m.receiver_index {
                self.bind_method_receiver(self_ty, m, self_writable)?;
            }
            // Parameter annotations follow the initialized-local rule
            // (pin-attested): a bare origin-slotted generic infers per call,
            // a partial application that omits an origin slot rejects, and a
            // placeholder marks the slot explicitly inferred (a bare
            // `Pointer[T, _]` is concrete here only). A named `out` result
            // is the result, and resolves as one.
            let named_result = p.is_named_result();
            let annotation = &p.ty;
            self.resolving_parameter_annotation.set(!named_result);
            let generated = self.generated_declaration.get();
            self.generated_declaration
                .set(generated || m.name.contains('$'));
            let resolved = if named_result && !m.name.contains('$') {
                self.resolve_return_annotation(annotation)
            } else if named_result {
                self.resolve_generated_return_annotation(annotation)
            } else {
                self.resolve_storage_annotation(annotation, super::StorageStrictness::AllowBare)
            };
            self.generated_declaration.set(generated);
            self.resolving_parameter_annotation.set(false);
            let mut pty = declare_existential(resolved?, owner, &mut declared)?;
            pty = match p.kind {
                mojito_ast::ast::ParamKind::Variadic => {
                    self.variadic_collector_ty(pty, p.convention)
                }
                mojito_ast::ast::ParamKind::KwVariadic => {
                    self.kwargs_collector_ty(pty, &format!("keyword collector '{}'", p.name))?
                }
                mojito_ast::ast::ParamKind::Regular => pty,
            };
            param_tys.push(pty.clone());
            let writable = ref_parameter_is_writable(p, &self.enclosing_param_decls, self);
            let binder = matches!(p.convention, Some(mojito_ast::ast::ArgConvention::Ref))
                .then(|| self.reference_parameter_clause_binder(p.origin.as_deref()))
                .flatten();
            self.bind_parameter(
                BodyParam {
                    name: &p.name,
                    kind: p.kind,
                    convention: p.convention,
                },
                &pty,
                writable,
                binder,
            )?;
            self.register_reference_binder(&p.name, p.convention, p.origin.as_deref());
        }
        if m.receiver_index >= m.params.len() {
            self.bind_method_receiver(self_ty, m, self_writable)?;
        }
        let method_decls = ParamDecl::argument_decls(&declared);
        let constructs = m.self_convention == Some(mojito_ast::ast::ArgConvention::Out);
        let none: Ty = TyKind::None.into();
        let result = if constructs { &none } else { ret_ty };
        if let Some(error) =
            self.builtin_signature_rejection(&m.decorators, &m.params, &param_tys, result)
        {
            return Err(error);
        }
        self.check_method_body(MethodBody {
            name: &m.name,
            params: m
                .params
                .iter()
                .map(|param| BodyParam {
                    name: &param.name,
                    kind: param.kind,
                    convention: param.convention,
                })
                .collect(),
            receiver: BodyReceiver {
                writable: self_writable,
                lent: m.has_self && receiver_is_lent(m.self_convention, m.self_origin.as_deref()),
            },
            initializing: matches!(m.self_convention, Some(mojito_ast::ast::ArgConvention::Out))
                && matches!(
                    lifecycle_method_name(m),
                    "__init__" | "__copyinit__" | "__moveinit__"
                ),
            effect_key,
            method_decls: &method_decls,
            ref_return,
            return_annotation: Self::body_return_annotation(
                m.ret.as_ref(),
                m.ret_reference.as_ref(),
                &m.name,
            ),
            generic: !m.type_params.is_empty(),
            ret_ty,
            body: &m.body,
        })?;
        self.builtin_call_rejection(&m.decorators, &m.body)
            .map_or(Ok(()), Err)
    }

    /// Declare a method's receiver `self` at `self_ty`, rooting the loans
    /// its value carries at its own place.
    pub(super) fn bind_receiver(&mut self, self_ty: &Ty, writable: bool) -> Result<(), TypeError> {
        self.declare_with_mutability("self", self_ty.clone(), writable)?;
        if self.type_carries_loans(self_ty)
            && let Some(owner) = self.lookup_owner("self")
        {
            self.set_aggregate_origins(
                "self",
                vec![mojito_types::origin::Origin::Place(
                    mojito_types::origin::OriginPlace {
                        root: owner,
                        path: Vec::new(),
                    },
                )],
            );
        }
        Ok(())
    }

    /// Declare a method's parameter `param` at its body type `pty`: a `ref`
    /// one as a reference parameter (`binder` the enclosing struct's origin
    /// binder its clause names), and every one rooting the loans its value
    /// carries at its own place.
    pub(super) fn bind_parameter(
        &mut self,
        param: BodyParam<'_>,
        pty: &Ty,
        writable: bool,
        binder: Option<(
            mojito_types::origin::OriginParamId,
            mojito_types::origin::Mutability,
        )>,
    ) -> Result<(), TypeError> {
        let BodyParam {
            name,
            kind,
            convention,
        } = param;
        self.declare_with_mutability(
            name,
            pty.clone(),
            kind == mojito_ast::ast::ParamKind::KwVariadic || param.is_named_result() || writable,
        )?;
        self.record_owned_pack(name, kind, convention);
        if matches!(convention, Some(mojito_ast::ast::ArgConvention::Ref)) {
            self.register_reference_parameter(name, pty.clone(), writable, binder);
        }
        if self.type_may_carry_loans(pty)
            && let Some(owner) = self.lookup_owner(name)
        {
            self.set_aggregate_origins(
                name,
                vec![mojito_types::origin::Origin::Place(
                    mojito_types::origin::OriginPlace {
                        root: owner,
                        path: Vec::new(),
                    },
                )],
            );
        }
        Ok(())
    }

    /// Check a method's body over its bound receiver and parameters, in the
    /// transfer frame its effect key names, and commit the effects it
    /// records.
    pub(super) fn check_method_body(&mut self, method: MethodBody<'_>) -> Result<(), TypeError> {
        let MethodBody {
            name,
            params,
            receiver,
            initializing,
            effect_key,
            method_decls,
            ref_return,
            return_annotation,
            generic,
            ret_ty,
            body,
        } = method;
        // `self` is writable in a `mut self` method, or an `out self` `__init__`
        // (which assigns its fields). Restored after the body.
        let saved = std::mem::replace(&mut self.self_mutable, receiver.writable);
        let saved_initializing = std::mem::replace(&mut self.self_initializing, initializing);
        let saved_lent = std::mem::replace(&mut self.self_lent, receiver.lent);
        let regular = || {
            params.iter().filter(|param| {
                param.kind == mojito_ast::ast::ParamKind::Regular && !param.is_named_result()
            })
        };
        let owners: Vec<_> = regular()
            .map(|param| {
                self.lookup_owner(param.name)
                    .expect("bound method parameter")
            })
            .collect();
        let self_owner = self.lookup_owner("self");
        let mut allowed: HashSet<_> = owners.iter().copied().collect();
        allowed.extend(self_owner);
        // Variadic collectors are parameters too: a loan rooted at the
        // callee-owned pack moves outward with the stored value (the
        // bundled Tuple constructor stores its `*args` collector into
        // `self.storage`).
        allowed.extend(
            params
                .iter()
                .filter(|param| param.kind != mojito_ast::ast::ParamKind::Regular)
                .filter_map(|param| self.lookup_owner(param.name)),
        );
        self.aggregate_escape_contexts
            .push((self.scopes.len().saturating_sub(1), allowed));
        self.transfer_frames.borrow_mut().push(TransferFrame {
            callable: effect_key,
            param_owners: owners.clone(),
            param_borrowed: regular()
                .map(|param| {
                    matches!(
                        param.convention,
                        Some(
                            mojito_ast::ast::ArgConvention::Mut
                                | mojito_ast::ast::ArgConvention::Ref
                        )
                    )
                })
                .collect(),
            self_owner,
            value_callables: method_decls
                .iter()
                .filter_map(|decl| match decl {
                    ParamDecl::Value { name, .. } if decl.binds_callables() => {
                        Some(name.trim_start_matches('*').to_string())
                    }
                    _ => None,
                })
                .collect(),
            effects: Vec::new(),
            recorded: Vec::new(),
            latent_escapes: false,
            call_throughs: Vec::new(),
        });
        self.raise_observation_frames
            .borrow_mut()
            .push((self.handled_raise_depth, false));
        self.return_ref_contracts.push(ref_return.map(|signature| {
            (
                signature,
                owners,
                self_owner.map(|root| mojito_types::origin::OriginPlace {
                    root,
                    path: Vec::new(),
                }),
            )
        }));
        self.return_annotations.push(return_annotation);
        // A method body is a function scope for nested closures just as a
        // top-level `def` body is. In particular, an explicit capture list on a
        // method-local function may name `self`, parameters, and method locals.
        self.function_bases.push(self.scopes.len() - 1);
        let named_result = params.iter().find(|param| param.is_named_result());
        self.named_result_context
            .push(match (initializing, named_result, self.lookup("self")) {
                (true, _, Some(receiver)) => super::BodyResult::Receiver(receiver.clone()),
                (_, Some(_), _) => super::BodyResult::Named,
                _ => super::BodyResult::Returned,
            });
        self.deferred_result_bodies
            .push(matches!(ret_ty.kind(), TyKind::KgenDeferred));
        count_body_inference(!self.self_decls.is_empty() || generic, || {
            self.method_site
                .as_ref()
                .map_or_else(|| name.to_string(), |(_, owner)| format!("{owner}.{name}"))
        });
        let result = self.check_block(body, Some(ret_ty), false);
        self.named_result_context.pop();
        self.deferred_result_bodies.pop();
        self.function_bases.pop();
        self.return_annotations.pop();
        self.return_ref_contracts.pop();
        self.raise_observation_frames.borrow_mut().pop();
        if let Some(frame) = self.transfer_frames.borrow_mut().pop() {
            self.top_level_callables
                .borrow_mut()
                .insert(frame.callable.clone());
            if !frame.effects.is_empty() {
                // A bundled seed is never inferred from the body, so what
                // the body records joins it.
                let mut effects = seeded_transfer_effects()
                    .remove(&frame.callable)
                    .unwrap_or_default();
                for effect in frame.effects {
                    if !effects.contains(&effect) {
                        effects.push(effect);
                    }
                }
                self.transfer_effects
                    .borrow_mut()
                    .insert(frame.callable.clone(), effects);
            }
            if !frame.call_throughs.is_empty() {
                self.call_through_effects
                    .borrow_mut()
                    .insert(frame.callable, frame.call_throughs);
            }
        }
        self.aggregate_escape_contexts.pop();
        self.self_mutable = saved;
        self.self_initializing = saved_initializing;
        self.self_lent = saved_lent;
        result?;
        let reach = |stmt: &Stmt| self.stmt_reach(stmt);
        let completes = match named_result {
            Some(result) => definitely_initializes_named_result(body, result.name, &reach),
            None => *ret_ty == TyKind::None || definitely_returns(body, &reach),
        };
        if !completes {
            return Err(TypeError::MissingReturn(name.to_string()));
        }
        Ok(())
    }

    /// Type a struct construction `Name[param_args](args)` (the fieldwise
    /// constructor). Type parameters are supplied explicitly or inferred from the
    /// field arguments; value parameters must be supplied explicitly.
    /// Record the `ref [origin]` constructor-argument borrows for a
    /// construction call: the constructed aggregate keeps each lent place
    /// alive through the binding's loans (a view constructor's contract),
    /// however the argument was spelled: a keyword `ref[Self.origin] to`
    /// lends as a positional one does.
    pub(in crate::checker) fn record_constructor_reference_borrows(
        &self,
        span: &SourceSpan,
        ref_params: &[Option<mojito_types::origin::RefSig>],
        slots: &[ArgSlot],
    ) {
        let mut arguments = Vec::new();
        for (parameter, signature) in ref_params.iter().enumerate() {
            let Some(signature) = signature else { continue };
            let source = match slots.get(parameter) {
                Some(ArgSlot::Positional(index)) => {
                    mojito_checked::checked::CheckedCallArgumentSource::Positional(*index)
                }
                Some(ArgSlot::Keyword(index)) => {
                    mojito_checked::checked::CheckedCallArgumentSource::Keyword(*index)
                }
                Some(ArgSlot::Default) | None => continue,
            };
            arguments.push((
                source,
                signature.mutability == mojito_types::origin::SigMutability::Mutable,
            ));
        }
        if !arguments.is_empty() {
            self.record_at(span.clone()).borrowed_arguments = Some(arguments);
        }
    }

    /// The type and symbol of a static read through a non-parametric
    /// struct (`S.inc`, an enum case `Token.integer`) as a value at
    /// `expected`, at the arguments a bracket over it binds (`S.gst[3]`).
    /// `None` for any other member, and for a parametric struct's static,
    /// whose symbol names the struct's instance.
    fn static_value_symbol(
        &self,
        expression: &Expr,
        (object, field): (&Expr, &str),
        arguments: &[mojito_ast::ast::ParamArg],
        expected: &Ty,
    ) -> Result<Option<(Ty, FuncSymbolRef)>, TypeError> {
        if !matches!(self.static_method_owner(object, field), Some((_, false))) {
            return Ok(None);
        }
        let span = expression.source_span();
        let Some(actual) = self.infer_static_method_value(
            span.clone(),
            (object, field),
            arguments,
            Some(expected),
            true,
        )?
        else {
            return Ok(None);
        };
        Ok(self
            .fact(&span, |facts| facts.overload_target.as_ref())
            .map(|symbol| (actual, self.specialization_ref(expression, symbol))))
    }

    /// Declare method `m`'s receiver, if it has one: a refined
    /// initializer's `self` has its refined type, while `Self` stays the
    /// struct at its own binders, as at the pin.
    fn bind_method_receiver(
        &mut self,
        self_ty: &Ty,
        m: &Method,
        writable: bool,
    ) -> Result<(), TypeError> {
        if !m.has_self {
            return Ok(());
        }
        let receiver = match &m.self_type {
            Some(annotation) if m.self_convention == Some(ArgConvention::Out) => {
                self.ty_from_anno(annotation)?
            }
            _ => self.custom_receiver(m)?.unwrap_or_else(|| self_ty.clone()),
        };
        self.bind_receiver(&receiver, writable)?;
        if m.self_convention == Some(ArgConvention::Ref) {
            let binder = self.reference_parameter_clause_binder(m.self_origin.as_deref());
            self.register_reference_parameter("self", receiver, writable, binder);
        }
        self.register_reference_binder("self", m.self_convention, m.self_origin.as_deref());
        Ok(())
    }

    /// A construction is its `__init__`'s call: its arguments bind and
    /// alias-check as a call's do, and a raising initializer makes it a
    /// raising call.
    fn record_constructor_call(
        &self,
        span: &SourceSpan,
        name: &str,
        (binding, constructed): (&ConstructorBinding<'_>, Option<ConstructedInstance<'_>>),
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<(), TypeError> {
        let (effective, _) = self.solve_call_origins(
            binding.slots,
            binding.conventions,
            binding.ref_params,
            None,
            args,
            kwargs,
        )?;
        let exclusivity = &binding.exclusivity;
        let copied_reads = binding
            .slots
            .iter()
            .enumerate()
            .map(|(index, slot)| {
                let argument = match slot {
                    ArgSlot::Positional(position) => &args[*position],
                    ArgSlot::Keyword(position) => &kwargs[*position].value,
                    ArgSlot::Default => return Ok(false),
                };
                let Some(parameter) = exclusivity.bound.get(index) else {
                    return Ok(false);
                };
                let ty = self.infer_with_expected(argument, parameter, true)?;
                let convention = effective.get(index).copied().flatten();
                Ok(self.argument_is_independent_copy(convention, argument, &ty))
            })
            .collect::<Result<Vec<_>, TypeError>>()?;
        self.check_free_call_aliasing(
            &ExclusivityCallee {
                name: &exclusivity.callee,
                parameter_names: exclusivity.parameter_names,
                declared: &exclusivity.declared,
                bound: &exclusivity.bound,
                nested_origins: exclusivity.nested_origins,
                collected: Some(&exclusivity.gathered),
                initializer: true,
            },
            &effective,
            &copied_reads,
            binding.slots,
            args,
            kwargs,
        )?;
        self.record_call_conventions(
            span,
            binding.slots,
            &effective,
            &self.declared_slots(
                binding.conventions,
                &exclusivity.declared,
                &exclusivity.bound,
            ),
            binding.collected,
        );
        self.record_argument_borrows(
            binding.slots,
            &effective,
            binding.collected,
            args,
            kwargs,
            None,
        );
        self.record_constructor_reference_borrows(span, binding.ref_params, binding.slots);
        self.record_constructor_parameters(span, binding, &effective, args, kwargs);
        if let Some(constructed) = constructed {
            self.record_construction_contract(span, binding, &effective, constructed, args);
        }
        if binding.raises
            && let error = binding.error.cloned().unwrap_or_else(Ty::error)
            && *error != TyKind::Never
        {
            self.require_call_error(
                span.clone(),
                format!("call to raising constructor '{name}'"),
                error,
            )?;
        }
        Ok(())
    }

    /// Record the contract the construction at `span` bound to the
    /// initializer its `overload_target` names, where it stands in a
    /// compile-time position: its application applies that initializer at
    /// the `constructed` instance, as upstream's `emitCallInParamContext`
    /// wraps the call its `CallEmitter` bound in `#pop.apply`. A
    /// construction whose collector's run is not each of its gathered
    /// arguments records none.
    fn record_construction_contract(
        &self,
        span: &SourceSpan,
        binding: &ConstructorBinding<'_>,
        effective: &[Option<ArgConvention>],
        constructed: ConstructedInstance<'_>,
        args: &[Expr],
    ) {
        if self.crosses_to_runtime() {
            return;
        }
        let Some(target) = self.fact(span, |facts| facts.overload_target.as_ref()) else {
            return;
        };
        let exclusivity = &binding.exclusivity;
        // A collector over its struct's type pack (`*args: *Self.Ts`) takes
        // each argument at the pack's element the instance binds; any other
        // at the element type the call bound.
        let pack = exclusivity
            .gathered
            .elements
            .first()
            .and_then(|(_, types)| types.first())
            .filter(|declared| {
                matches!(declared.kind(), TyKind::Param { binder, .. } if binder.name.starts_with('*'))
            })
            .map(|declared| {
                let (owner, instance_args) = nominal_parts(constructed.instance)?;
                let info = self.structs.get(
                    mojito_symbol::symbol::specialization_template(owner).unwrap_or(owner),
                )?;
                match self
                    .substitute_variadic_at(declared, info, &instance_args)
                    .kind()
                {
                    TyKind::RuntimePack(elements) => Some(elements.clone()),
                    _ => None,
                }
            });
        let gathered = exclusivity
            .gathered
            .elements
            .iter()
            .enumerate()
            .map(|(index, (argument, types))| {
                let position = args
                    .iter()
                    .position(|candidate| std::ptr::eq(candidate, *argument))?;
                let ty = match &pack {
                    Some(elements) => elements.as_ref()?.get(index)?.clone(),
                    None => types.last()?.clone(),
                };
                Some((position, ty))
            })
            .collect::<Option<Vec<_>>>();
        let Some(gathered) =
            gathered.filter(|gathered| gathered.len() == binding.collected.positions.len())
        else {
            return;
        };
        let by_address = self.declared_by_address_slots(
            binding.conventions,
            &exclusivity.declared,
            &exclusivity.bound,
        );
        let contract = Self::bound_call_contract(
            target,
            super::method_calls::BoundCall {
                slots: constructed.call_slots.unwrap_or(binding.slots),
                param_types: &exclusivity.bound,
                conventions: binding.conventions,
                effective,
                by_address: &by_address,
                gathered,
                collector_convention: exclusivity.gathered.convention,
                param_decls: constructed.own.to_vec(),
                instantiated_args: constructed.own_declared.to_vec(),
                result: constructed.instance.clone(),
                reference_result: None,
                raises: binding
                    .raises
                    .then(|| binding.error.cloned().unwrap_or_else(Ty::error)),
            },
        );
        self.record_at(span.clone()).selected_call = Some(Box::new(contract));
    }

    /// Record the parameter each argument of the construction at `span`
    /// binds, as a free call records its callee's: one per positional
    /// argument in order (a gathered one binds the collector), then one per
    /// keyword argument, so the call-result aliasing rule judges an
    /// initializer call as any call.
    fn record_constructor_parameters(
        &self,
        span: &SourceSpan,
        binding: &ConstructorBinding<'_>,
        effective: &[Option<ArgConvention>],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) {
        let exclusivity = &binding.exclusivity;
        let slot_parameter = |index: usize| {
            Some(super::CallParameter {
                name: exclusivity.parameter_names.get(index)?.clone(),
                convention: effective.get(index).copied().flatten(),
                ty: exclusivity.bound.get(index)?.clone(),
            })
        };
        let gathered = &exclusivity.gathered;
        let positional = (0..args.len()).map(|position| {
            binding
                .slots
                .iter()
                .position(|slot| matches!(slot, ArgSlot::Positional(p) if *p == position))
                .map_or_else(
                    || {
                        gathered
                            .elements
                            .iter()
                            .find(|(argument, _)| {
                                std::ptr::eq(*argument, std::ptr::from_ref(&args[position]))
                            })
                            .and_then(|(_, types)| {
                                Some(super::CallParameter {
                                    name: gathered.name.to_string(),
                                    convention: gathered.convention,
                                    ty: types.last()?.clone(),
                                })
                            })
                    },
                    slot_parameter,
                )
        });
        let keywords = binding
            .slots
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| {
                matches!(slot, ArgSlot::Keyword(position) if *position < kwargs.len())
                    .then(|| slot_parameter(index))
                    .flatten()
            });
        if let Some(parameters) = positional
            .chain(keywords.map(Some))
            .collect::<Option<Vec<_>>>()
        {
            self.call_parameters
                .borrow_mut()
                .insert(span.clone(), parameters);
        }
    }

    /// Each method parameter default fits its parameter's type and names no
    /// runtime binding.
    /// Check each default of `m`, whose whole declared list is `declared`:
    /// per declared parameter, the type its default solves the binders its
    /// type names to.
    fn check_method_defaults(
        &self,
        m: &Method,
        declared: &[ParamDecl],
    ) -> Result<Vec<Option<Ty>>, TypeError> {
        super::statements::reject_default_lambdas(&m.params)?;
        m.params
            .iter()
            .map(|param| {
                param.default.as_ref().map_or(Ok(None), |default| {
                    self.check_parameter_default(
                        (&param.name, default),
                        &self.ty_from_anno(&param.ty)?,
                        declared,
                    )
                })
            })
            .collect()
    }

    /// A method parameter `name`'s default fits its type `expected`, or the
    /// type it solves the binders of `declared` that type names to, which is
    /// returned ([`Self::check_default_fits`]), and names no runtime binding.
    pub(super) fn check_parameter_default(
        &self,
        (name, default): (&str, &Expr),
        expected: &Ty,
        declared: &[ParamDecl],
    ) -> Result<Option<Ty>, TypeError> {
        if let Some(name) = self.dynamic_default_reference(default) {
            return Err(TypeError::DynamicDefault(name));
        }
        let found = self.infer_in_context(default, expected, true)?;
        self.record_default_literal_materialization(default, &found, expected)?;
        self.check_default_fits((name, default), (&found, expected), declared, &|| {
            format!("default value of method parameter '{name}'")
        })
    }

    /// Record the conversion of a numeric-literal default (`= TWO`, `= K + 1`)
    /// to its parameter's type, as upstream converts the default
    /// expression at the parameter (`#pop.int_literal_convert`) before the
    /// call binds it. A spelled literal (`= 3`, `= -0.5`) is the default's
    /// constant, which the call materializes at the parameter itself.
    pub(super) fn record_default_literal_materialization(
        &self,
        default: &Expr,
        found: &Ty,
        expected: &Ty,
    ) -> Result<(), TypeError> {
        fn spelled_literal(expression: &Expr) -> bool {
            match &expression.kind {
                ExprKind::Int(_) | ExprKind::Float(_) => true,
                ExprKind::Prefix(
                    mojito_ast::ast::PrefixOp::Neg | mojito_ast::ast::PrefixOp::Pos,
                    operand,
                ) => spelled_literal(operand),
                _ => false,
            }
        }
        if found.kind().is_numeric_literal()
            && !expected.kind().is_numeric_literal()
            && !spelled_literal(default)
        {
            self.record_literal_materializations(default, found, expected)?;
        }
        Ok(())
    }

    /// The pack a bare construction of a variadic struct (`Pair((1, True))`,
    /// no `[...]` arguments on a struct keyed by exactly one type pack) must
    /// infer from the constructor it selects; `None` for every other call.
    /// The public `Tuple` is its own request kind and is left out.
    fn inferred_construction_pack<'d>(
        name: &str,
        decls: &'d [ParamDecl],
        param_args: &[mojito_ast::ast::ParamArg],
    ) -> Option<&'d str> {
        if !param_args.is_empty()
            || name == LangItem::Tuple.linked()
            || name == LangItem::TString.linked()
        {
            return None;
        }
        ParamDecl::sole_type_pack(decls).map(ParamDecl::spelling)
    }

    /// A bare construction of a variadic struct infers the pack only from a
    /// constructor parameter that spells it — a spread (`Tuple[*Self.Ts]`) or
    /// the `*args: *Self.Ts` collector. A constructor naming the pack nowhere
    /// (`Variant.__init__[T](out self, var value: T)`) leaves it unknown; it
    /// is not silently the empty pack.
    fn reject_unconstrained_pack(
        name: &str,
        decls: &[ParamDecl],
        param_args: &[mojito_ast::ast::ParamArg],
        constructed: Option<&Ty>,
        patterns: &[Ty],
    ) -> Result<(), TypeError> {
        let Some(pack) = Self::inferred_construction_pack(name, decls, param_args)
            .filter(|_| constructed.is_none())
        else {
            return Ok(());
        };
        let names_pack = |ty: &Ty| {
            matches!(ty.kind(), TyKind::Param { binder, .. }
                if binder.name.starts_with('*') && binder.name.trim_start_matches('*') == pack)
        };
        if patterns
            .iter()
            .any(|pattern| mojito_types::types::mentions(pattern, &names_pack))
        {
            return Ok(());
        }
        Err(TypeError::CannotInferTypeParam {
            name: name.to_string(),
            param: pack.to_string(),
        })
    }

    /// What a bare variadic-struct construction does once its pack is
    /// solved. The pack is recorded keyed by the call occurrence: the
    /// compiler's discovery loop replays a closed recording as the struct
    /// specialization the elaborator then rewrites the call to (the
    /// scalar-range constructor rewrite's shape). When that specialization
    /// is already declared (an earlier round minted it for another
    /// occurrence, or the same round's clone annotations spell it), the call
    /// types as the concrete struct's construction: it is checked against
    /// the constructor it will be rewritten to, and its type agrees with
    /// every annotation already spelling the specialization. `None` leaves
    /// the call to the template's own constructor path — for every other
    /// call, and while the specialization is not declared yet.
    fn finish_variadic_construction(
        &self,
        span: &SourceSpan,
        name: &str,
        param_args: &[mojito_ast::ast::ParamArg],
        tyargs: &[TyArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Option<Result<Ty, TypeError>> {
        let decls = &self.structs.get(name)?.decls();
        Self::inferred_construction_pack(name, decls, param_args)?;
        self.record_at(span.clone()).generic_instantiation =
            Some(mojito_checked::checked::GenericInstantiation {
                callee: name.to_string(),
                arguments: tyargs.to_vec(),
            });
        let [list] = tyargs else {
            return None;
        };
        let Some(pack @ CtValue::Tuple(_)) = list.as_value() else {
            return None;
        };
        let specialization =
            mojito_symbol::symbol::mangle(name, std::slice::from_ref(pack)).ok()?;
        if !self.structs.contains_key(&specialization) {
            return None;
        }
        Some(self.infer_construction(span, &specialization, &[], args, kwargs))
    }

    /// The pack a constructor candidate's collector takes whole when the
    /// call forwards one still a parameter (`Tuple(*args^)`): it binds to
    /// the collector as a call's does, which checks its ownership and bounds
    /// and solves the struct's pack to the caller's. `Ok(None)` when the
    /// call forwards no pack; an error when this candidate cannot take the
    /// spread, with the binding failure the miss reports when there is one.
    /// An unpack among other operands of an owned collector is upstream's
    /// error; of a read one, a concatenation no constructor takes yet
    /// (`docs/non-goals.md`).
    fn constructor_forwarded_pack(
        &self,
        name: &str,
        sig: &MethodSig,
        args: &[Expr],
        matched: &mojito_ast::call::CallSlots,
    ) -> Result<Option<Ty>, Option<TypeError>> {
        let forwards = self
            .forwarded_pack_arguments(name, args, sig.variadic.is_some())
            .map_err(|_| None)?;
        let Some(collector) = sig.variadic.as_ref() else {
            return Ok(None);
        };
        let owned = sig.variadic_convention == Some(ArgConvention::Var);
        match Self::bind_spreads(name, matched, &forwards).map_err(|_| None)? {
            None => Ok(None),
            Some(SpreadBinding::Whole(position)) => {
                let (_, pack) = &forwards[0];
                self.bind_forwarded_pack(name, &args[position], pack, collector, Some(owned))
                    .map(Some)
                    .map_err(Some)
            }
            Some(SpreadBinding::Concatenated) => {
                let reason = if owned {
                    "cannot concatenate an unpacked pack into an owned variadic pack"
                } else {
                    "concatenating an unpacked pack into a constructor's variadic pack is not \
                     supported"
                };
                Err(Some(TypeError::BadCall {
                    func: name.to_string(),
                    reason: reason.to_string(),
                }))
            }
        }
    }

    /// Record a construction's compile-time arguments as a generic `def`
    /// call records its own: the struct's, then the selected constructor's
    /// own, in the layout the constructor's declaration restates them
    /// (`Counter[4](1)` calls `Counter[4].__init__`). A bracket argument
    /// solved to a closed value is the construction's parameter attribute,
    /// so the call lowers no run-time form for it; `bracket` pairs the
    /// struct's whole declared list with its application. The recorded
    /// arguments bind the constructor's whole declared list, the struct's
    /// then its own (`own`): `arguments` solve the struct's argument view
    /// then the own one, and `own_declared` is the call's solution over
    /// the own whole list, its origin binders bound as the call's one solve
    /// bound them. The struct's origin binders are left for the constructed
    /// type to bind ([`Self::bind_constructed_origins`]).
    pub(super) fn record_construction_instantiation(
        &self,
        span: &SourceSpan,
        name: &str,
        bracket: (&[ParamDecl], &[mojito_ast::ast::ParamArg]),
        own: &[ParamDecl],
        (arguments, own_declared): (&[TyArg], &[TyArg]),
    ) {
        let struct_params = self
            .structs
            .get(name)
            .map_or_default(|info| info.params.as_slice());
        if struct_params.is_empty() && own.is_empty() {
            return;
        }
        let (decls, param_args) = bracket;
        self.record_folded_bracket_attributes(
            span,
            &crate::checker::call_inference::folded_parameter_attributes(
                decls, param_args, arguments,
            ),
        );
        let struct_view = ParamDecl::argument_binders(struct_params).count();
        let arguments = match arguments.split_at_checked(struct_view) {
            Some((struct_arguments, _)) if own_declared.len() == own.len() => self
                .declared_call_arguments(struct_params, struct_arguments, &HashMap::new(), None)
                .into_iter()
                .chain(own_declared.iter().cloned())
                .collect(),
            _ => {
                let declared: Vec<ParamDecl> = struct_params.iter().chain(own).cloned().collect();
                self.declared_call_arguments(&declared, arguments, &HashMap::new(), None)
            }
        };
        self.record_at(span.clone()).generic_instantiation =
            Some(mojito_checked::checked::GenericInstantiation {
                callee: name.to_string(),
                arguments,
            });
    }

    /// The initializer's own list an explicit `T.__init__[ks](…)` spelled
    /// for the construction at `span`, marked bound; empty for any other
    /// construction.
    fn spelled_initializer_args_at(&self, span: &SourceSpan) -> Vec<mojito_ast::ast::ParamArg> {
        self.spelled_initializer_args
            .borrow()
            .get(span)
            .map_or_default(|(arguments, bound)| {
                bound.set(true);
                arguments.clone()
            })
    }

    /// The exact lowered `__init__` a zero-argument construction of `target`
    /// selects, as upstream's `emitConstructorCall` resolves `C()` with no
    /// operands: among the overloads no argument binds whose `where` clause
    /// holds under `target`'s arguments, the best ranked.
    pub(super) fn empty_constructor(&self, target: &Ty) -> Result<String, TypeError> {
        let Some((name, arguments)) = target.kind().as_non_pointer_struct() else {
            return Err(TypeError::InvariantViolation(format!(
                "empty construction of non-nominal '{target}'"
            )));
        };
        let no_constructor = || TypeError::BadCall {
            func: name.to_string(),
            reason: "no matching constructor for a call with no arguments".to_string(),
        };
        let info = self.structs.get(name).ok_or_else(no_constructor)?;
        let sigs = info.methods.get("__init__").ok_or_else(no_constructor)?;
        let ranked = sigs
            .iter()
            .filter(|sig| {
                mojito_ast::call::match_call_slots(
                    &sig.names,
                    &sig.required,
                    sig.positional_only,
                    sig.keyword_only,
                    0,
                    &[],
                    mojito_ast::call::CallVariadics {
                        positional: sig.variadic.is_some(),
                        keyword: sig.kw_variadic.is_some(),
                    },
                )
                .is_ok()
                    && self
                        .method_constraint_result(sig, &[], &info.params, arguments)
                        .is_ok()
                    && sig.refined_self.as_ref().is_none_or(|refined| {
                        self.self_instance_ty(name).is_some_and(|instance| {
                            refinement_admits(refined, &instance, &sig.decls(), &[], target)
                        })
                    })
            })
            .map(|sig| {
                let rank = overload_rank(
                    0,
                    sig.variadic.is_some(),
                    baked_decl_count(&sig.decls()),
                    !decls_are_concrete(&sig.decls()),
                );
                (rank, sig)
            })
            .collect::<Vec<_>>();
        let best = ranked.iter().map(|(rank, _)| *rank).min();
        let sig = match ranked
            .iter()
            .filter(|(rank, _)| Some(*rank) == best)
            .collect::<Vec<_>>()
            .as_slice()
        {
            [] => return Err(no_constructor()),
            [(_, sig)] => *sig,
            _ => {
                return Err(TypeError::BadCall {
                    func: name.to_string(),
                    reason: "ambiguous overloaded constructor call".to_string(),
                });
            }
        };
        if sig.raises {
            return Err(TypeError::Unsupported(format!(
                "a collection built by '{name}'s raising empty constructor"
            )));
        }
        Ok(selected_method_symbol(
            name,
            "__init__",
            sig,
            self.self_instance_ty(name).as_ref(),
        ))
    }

    /// The call diagnostic of a constructor candidate whose availability
    /// clause fails for the constructed type, which is then no candidate.
    /// `method_arguments` bind the constructor's own parameters; a caller
    /// that has not solved them leaves the clause to the per-call clone.
    fn unavailable_constructor(
        &self,
        name: &str,
        sig: &MethodSig,
        method_arguments: &[TyArg],
        struct_decls: &[ParamDecl],
        struct_arguments: &[TyArg],
    ) -> Option<TypeError> {
        if !struct_decls.is_empty() && method_arguments.len() < sig.decls().len() {
            return None;
        }
        self.method_constraint_result(sig, method_arguments, struct_decls, struct_arguments)
            .err()
            .map(|failure| TypeError::BadCall {
                func: name.to_string(),
                reason: failure.reason(),
            })
    }

    /// The patterns and actuals a construction of `name` solves the
    /// struct's parameters from: its bound arguments', led by the struct at
    /// its own binders against `constructed`, the instance the construction
    /// builds when one is known before the overloads are matched.
    pub(super) fn constructed_unification(
        &self,
        name: &str,
        constructed: Option<&Ty>,
        patterns: &[Ty],
        actuals: &[Ty],
    ) -> (Vec<Ty>, Vec<Ty>) {
        // The pattern in the instance's canonical form, as an elementwise
        // pack spreads (`Tuple[*Ts]`).
        let instance = self
            .self_instance_ty(name)
            .map(|instance| match instance.kind() {
                TyKind::Struct(_, arguments) if !instance.is_pointer() => {
                    Self::struct_instance_type(name, arguments.clone())
                }
                _ => instance,
            });
        match constructed.zip(instance) {
            Some((constructed, instance)) => (
                std::iter::once(instance)
                    .chain(patterns.iter().cloned())
                    .collect(),
                std::iter::once(constructed.clone())
                    .chain(actuals.iter().cloned())
                    .collect(),
            ),
            None => (patterns.to_vec(), actuals.to_vec()),
        }
    }

    /// The `(contract, callable)` pair each callable-bounded parameter
    /// pattern among `patterns` solves through: the `def(...)` its bound
    /// declares, against the contract the callable `actuals` binds it to
    /// declares (a closure's storage declares its closure trait) or the
    /// function type it is.
    pub(super) fn callable_bound_solve_pairs<'p>(
        &'p self,
        patterns: &'p [Ty],
        actuals: &'p [Ty],
    ) -> impl Iterator<Item = (Ty, Ty)> + 'p {
        patterns
            .iter()
            .zip(actuals)
            .filter_map(|(pattern, actual)| {
                let TyKind::Param {
                    callable_bound: Some(bound),
                    ..
                } = pattern.kind()
                else {
                    return None;
                };
                let callable = self
                    .declared_callable_contract(actual)
                    .unwrap_or_else(|| actual.clone());
                Some(((**bound).clone().into(), callable))
            })
    }

    /// What a construction's one solve reads for each bound argument
    /// ([`Self::reference_solve_pair`]): a `ref` argument whose clause
    /// names an `AddressSpace` binder (`ref[Self.origin,
    /// Self.address_space] to`) solves as the reference it lends, as a
    /// call's does. `slots` pairs each of the leading `patterns` with its
    /// parameter index; a pattern past them (a `*args` element) solves as
    /// it stands.
    pub(super) fn reference_solve_pairs(
        &self,
        (sig, struct_params): (&MethodSig, &[ParamDecl]),
        slots: &[(usize, &Expr, &Ty)],
        patterns: &[Ty],
        actuals: &[Ty],
    ) -> (Vec<Ty>, Vec<Ty>) {
        patterns
            .iter()
            .zip(actuals)
            .enumerate()
            .map(|(position, (pattern, actual))| match slots.get(position) {
                Some((index, expression, _)) => {
                    let (pattern, actual) = self.reference_solve_pair(
                        sig.ref_params.get(*index).and_then(Option::as_ref),
                        (pattern, actual),
                        expression,
                        &sig.declared,
                    );
                    let converted =
                        self.view_conversion_actual((&pattern, &actual), expression, struct_params);
                    (pattern, converted.unwrap_or(actual))
                }
                None => (pattern.clone(), actual.clone()),
            })
            .unzip()
    }

    /// The parameter type of `sig`, a single-parameter converting
    /// constructor of `name`, at the struct's arguments `struct_subst`
    /// solves and its value binders `struct_values` bind (`Scalar[Self.dtype]`
    /// is the target's), both before its own parameters are solved from
    /// `source`, whose types may spell the struct's binders as the caller's
    /// own (a `StringSpan` method converting `self`), the converted
    /// value's type (`__init__[T: Movable](out self, var value: T)` takes a
    /// `String` at `T = String`), with those own arguments in declaration
    /// order. A constructor whose one positional argument is its `*args`
    /// collector (`Error`'s `__init__[*Ts: Writable](out self, *args:
    /// *Ts)`) takes `source` as the collector's one element. `None` when
    /// its own parameters cannot be solved from `source` or `source` misses
    /// one of their bounds. The third component is the own origin binders
    /// the source bound, which the returned parameter already names.
    ///
    /// The conversion is the initializer's call on the source expression
    /// (`argument`): a `ref[o]` parameter naming one of its own origin
    /// binders binds `o` to the place the source lends and `o`'s `mut=`
    /// binder to its capability, as an explicit construction's argument
    /// does ([`Self::reference_solve_pair`]). Selected from the source's
    /// type alone (`argument` is `None`), the source lends an untracked
    /// stand-in at the capability the clause demands, which decides only
    /// whether the conversion applies.
    pub(super) fn conversion_constructor_parameter(
        &self,
        name: &str,
        sig: &MethodSig,
        (struct_subst, struct_values): (&TySubst, &mojito_types::param_expr::ParamBindings),
        (source, argument): (&Ty, Option<&Expr>),
    ) -> Option<(Ty, Vec<TyArg>, Option<ConstructorOriginBindings>)> {
        let collected = sig.params.is_empty() && sig.variadic.is_some();
        let parameter = match (sig.params.first(), &sig.variadic) {
            (None, Some(element)) => element,
            (parameter, _) => parameter?,
        };
        let pattern = mojito_types::types::replace_parameters(
            &self.param_context,
            &self.resolve_assoc_ty(&substitute(parameter, struct_subst)),
            struct_values,
            0,
        )
        .ok()?;
        // A literal element is materialized at its default type, as a
        // written `Error(42)` passes an `Int`.
        let defaulted;
        let source = if collected {
            defaulted = mojito_types::types::default_literal(source);
            &defaulted
        } else {
            source
        };
        let solved = match (own_reference_binder(sig), argument) {
            (Some(_), Some(argument)) => self.reference_solve_pair(
                sig.ref_params.first().and_then(Option::as_ref),
                (&pattern, source),
                argument,
                &sig.declared,
            ),
            (Some((signature, id)), None) => {
                let mutable = signature.mutability == mojito_types::origin::SigMutability::Mutable;
                super::call_inference::lent_reference_solve_pair(
                    (signature, &sig.declared),
                    id,
                    (&pattern, source),
                    (
                        mojito_types::origin::Origin::Untracked { mutable },
                        mojito_types::origin::Mutability::of(mutable),
                    ),
                    mojito_types::types::AddressSpaceSlot::GENERIC,
                )
            }
            (None, _) => (pattern.clone(), source.clone()),
        };
        let own = self
            .solve_constructor_own_params(
                name,
                sig,
                (&[], struct_subst),
                (&sig.names, std::iter::once(solved)),
            )
            .ok()?;
        // A collector's one element is the source, at the pack's solved
        // type.
        if collected {
            return Some((source.clone(), own.arguments, own.origins));
        }
        let parameter = own.apply(self, &pattern).ok()?;
        Some((parameter, own.arguments, own.origins))
    }

    pub(super) fn infer_construction(
        &self,
        span: &SourceSpan,
        name: &str,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<Ty, TypeError> {
        self.infer_construction_of(span, name, None, param_args, args, kwargs)
    }

    /// A construction of `name`, whose instance `constructed` names when an
    /// alias spells it without brackets (`Int32(x)` is `SIMD[DType.int32,
    /// 1](x)`): the instance binds the struct's parameters as an argument
    /// does, before the overloads are matched.
    pub(super) fn infer_construction_of(
        &self,
        span: &SourceSpan,
        name: &str,
        constructed: Option<&Ty>,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<Ty, TypeError> {
        let constructed = self.with_argument_memo(|| {
            self.infer_construction_ranked(span, name, constructed, param_args, args, kwargs)
        })?;
        self.bind_constructed_origins(span, name, &constructed);
        Ok(constructed)
    }

    /// The arguments of a construction of `name` that solved `arguments`,
    /// the struct's argument view and then its constructor's (declared
    /// `own`), over the constructor's whole declared list, as the call
    /// binds every declared parameter: the struct prefix is the
    /// `constructed` instance's own arguments
    /// ([`Self::constructed_prefix`]), then the constructor's, each own
    /// origin binder at the origin its argument bound it to
    /// (`own_origins`).
    pub(super) fn construction_arguments(
        &self,
        name: &str,
        constructed: &Ty,
        (own, own_origins): (
            &[ParamDecl],
            &HashMap<mojito_types::origin::OriginParamId, mojito_types::origin::Origin>,
        ),
        arguments: &[TyArg],
    ) -> Vec<TyArg> {
        let Some(info) = self.structs.get(name) else {
            return arguments.to_vec();
        };
        let declared: Vec<ParamDecl> = info.params.iter().chain(own).cloned().collect();
        let mut origins = Self::constructed_origins(info, name, constructed);
        origins.extend(own_origins.iter().map(|(id, origin)| (*id, origin.clone())));
        let derived = self.declared_call_arguments(&declared, arguments, &origins, None);
        Self::constructed_prefix(info, name, constructed, derived)
    }

    /// Bind the struct prefix of the arguments the construction at `span`
    /// recorded ([`Self::record_construction_instantiation`]) to the
    /// `constructed` instance's arguments, origins and their `mut=` binders
    /// included ([`Self::constructed_prefix`]).
    fn bind_constructed_origins(&self, span: &SourceSpan, name: &str, constructed: &Ty) {
        let Some(info) = self.structs.get(name) else {
            return;
        };
        let origins = Self::constructed_origins(info, name, constructed);
        if origins.is_empty() {
            return;
        }
        let decls = &info.params;
        let Some(recorded) = self
            .fact(span, |facts| facts.generic_instantiation.as_ref())
            .filter(|instantiation| {
                instantiation.callee == name && instantiation.arguments.len() >= decls.len()
            })
        else {
            return;
        };
        let view: Vec<TyArg> = ParamDecl::aligned_pairs(decls, &recorded.arguments)
            .filter(|(decl, _)| decl.is_argument_binder(decls))
            .map(|(_, argument)| argument.clone())
            .collect();
        let bound = Self::constructed_prefix(
            info,
            name,
            constructed,
            self.declared_call_arguments(decls, &view, &origins, None),
        );
        if let Some(instantiation) = self.record_at(span.clone()).generic_instantiation.as_mut() {
            instantiation.arguments.splice(..decls.len(), bound);
        }
    }

    /// `derived`, a construction's arguments over a list the struct
    /// `info`, named `name`, prefixes, with each struct parameter's slot
    /// the `constructed` instance's argument wherever that instance decides
    /// it, as upstream's constructor applies the type it builds as its
    /// struct prefix: `Pointer[mut=False, Int, o]`'s initializer is called
    /// with `mut = False`, whatever the origin's owner allows. `derived` as
    /// it stands when the instance spells no whole list (an erased or
    /// pack-keyed spelling).
    fn constructed_prefix(
        info: &StructInfo,
        name: &str,
        constructed: &Ty,
        mut derived: Vec<TyArg>,
    ) -> Vec<TyArg> {
        let decls = &info.params;
        let Some((_, instance)) =
            nominal_parts(constructed).filter(|(constructed, _)| *constructed == name)
        else {
            return derived;
        };
        if instance.len() != decls.len() || derived.len() < decls.len() {
            return derived;
        }
        for ((slot, argument), decl) in derived.iter_mut().zip(instance.iter()).zip(decls) {
            if !argument.is_unsolved()
                && !argument.leaves_open(decl)
                && !matches!(
                    argument,
                    TyArg::Origin(mojito_types::origin::Origin::Unbound, ..)
                )
            {
                slot.clone_from(argument);
            }
        }
        derived
    }

    /// The origin each origin binder of the struct `info`, named `name`,
    /// binds in the instance `constructed`, by binder.
    fn constructed_origins(
        info: &StructInfo,
        name: &str,
        constructed: &Ty,
    ) -> HashMap<mojito_types::origin::OriginParamId, mojito_types::origin::Origin> {
        let Some((_, instance)) =
            nominal_parts(constructed).filter(|(constructed, _)| *constructed == name)
        else {
            return HashMap::new();
        };
        info.instance_origin_bindings(&instance)
    }

    /// [`Self::infer_construction_of`] inside its argument memo.
    #[allow(clippy::too_many_lines, reason = "TODO: split this pass")]
    fn infer_construction_ranked(
        &self,
        span: &SourceSpan,
        name: &str,
        constructed: Option<&Ty>,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<Ty, TypeError> {
        let info = self.structs.get(name).ok_or_else(|| {
            TypeError::InvariantViolation(format!("constructor target '{name}' is not registered"))
        })?;
        // The application binds over the struct's whole declared list once,
        // here, as upstream binds a type's list in one solve: the explicit
        // origins are checked against the arguments binding those slots
        // once a constructor is selected.
        let mut bracket = self.struct_bracket(name, param_args)?;
        if let Some(instance) = constructed {
            bind_instance_origins(&mut bracket, info, instance);
        }
        let argument_subst =
            instance_argument_subst(info, name, constructed, &bracket.explicit.subst);
        // The initializer's own list of an explicit `T.__init__[ks](…)`:
        // the construction's bracket is always the type's.
        let own_args = self.spelled_initializer_args_at(span);
        if own_args.is_empty()
            && !kwargs.is_empty()
            && args.is_empty()
            && kwargs.len() == 1
            && kwargs[0].name == "copy"
        {
            return self.infer_copy_construction(
                span,
                name,
                info,
                constructed,
                kwargs,
                (param_args, &bracket),
            );
        }
        // A hand-written `def __init__(out self, …)` is the constructor: check the
        // call arguments against its parameters (the `self` receiver is implicit).
        // Takes precedence over `@fieldwise_init`. On a **generic** struct, the type
        // parameters are solved by unifying `__init__`'s parameter types against the
        // argument types — exactly as the fieldwise path unifies field types.
        if let Some(sigs) = info.methods.get("__init__") {
            if info.decls().is_empty() {
                // A bracket on a struct without argument binders binds its
                // origin binders alone; any other argument is the pin's
                // "unexpected parameter".
                let BoundParameters {
                    attributes: bracket_attributes,
                    ..
                } = self.resolve_explicit_use_params(
                    name,
                    &info.params,
                    (param_args, &bracket.explicit),
                    &[],
                    &[],
                )?;
                let mut matches = Vec::new();
                // The reason the last candidate failed its origin binding, so a
                // miss caused by an explicit-origin or pointer-permission
                // mismatch reports that, not a bare miss.
                let mut origin_failure: Option<TypeError> = None;
                // The availability clause of the first candidate the
                // arguments would have selected, which the miss reports.
                let mut availability_failure: Option<TypeError> = None;
                for sig in sigs {
                    // A constructor with its own compile-time parameters
                    // (`__init__[T: Movable](out self, var value: T)`)
                    // instantiates them from the arguments like any generic
                    // method; the resolved arguments feed per-call
                    // specialization.
                    let Ok(MethodInstantiation {
                        params,
                        variadic,
                        kw_variadic,
                        subst,
                        arguments: method_arguments,
                        declared: declared_arguments,
                        values,
                        attributes: bracket_attributes,
                        origin_bindings: own_bindings,
                        bracket_origins,
                        ..
                    }) = self.instantiate_method_generics(
                        &format!("{name}.__init__"),
                        sig,
                        &sig.params,
                        sig.variadic.as_ref(),
                        sig.kw_variadic.as_ref(),
                        &own_args,
                        args,
                        kwargs,
                        None,
                    )
                    else {
                        continue;
                    };
                    // A `Pointer` parameter over the struct's own origin
                    // binder binds that binder from its argument before
                    // scoring.
                    // The initializer's own origin binders its bracket and
                    // arguments bound, those of its bracket first, as
                    // `MethodInstantiation::bound_result` orders them.
                    let own: Vec<_> = bracket_origins
                        .into_iter()
                        .chain(
                            own_bindings
                                .into_iter()
                                .flat_map(|bound| bound.bound.origins),
                        )
                        .collect();
                    // The struct's binders bind against the declared
                    // parameters, the initializer's own binders still open:
                    // what the call bound those to is the caller's, whose
                    // binder ids may coincide with the struct's.
                    let patterns = if super::origins::declared_origin_binders(&sig.declared)
                        .next()
                        .is_some()
                    {
                        let Ok(patterns) = sig
                            .params
                            .iter()
                            .map(|declared| {
                                self.instantiated_ty(
                                    sig,
                                    (&method_arguments, &subst, &values),
                                    declared,
                                )
                            })
                            .collect::<Result<Vec<_>, _>>()
                        else {
                            continue;
                        };
                        patterns
                    } else {
                        params.clone()
                    };
                    let (params, origin_bindings) = match self.bind_constructor_pointer_params(
                        name,
                        sig,
                        (params, &patterns),
                        bracket.application(&own),
                        args,
                        kwargs,
                    )? {
                        Ok(bound) => bound,
                        Err(failure) => {
                            origin_failure = failure.or_else(|| origin_failure.take());
                            continue;
                        }
                    };
                    // The error an initializer generic over it (`raises E`)
                    // raises at this construction.
                    let Ok(error) = sig
                        .error
                        .as_ref()
                        .map(|error| {
                            self.instantiated_ty(sig, (&method_arguments, &subst, &values), error)
                        })
                        .transpose()
                    else {
                        continue;
                    };
                    let instantiation = method_instantiation_arguments(sig, &method_arguments);
                    let declared_instantiation =
                        method_declared_arguments(sig, &method_arguments, &declared_arguments);
                    if let Ok(scored) = self.score_method_call(
                        sig,
                        &params,
                        variadic.as_ref(),
                        kw_variadic.as_ref(),
                        args,
                        kwargs,
                    ) {
                        if let Some(unavailable) = self.unavailable_constructor(
                            name,
                            sig,
                            declared_instantiation
                                .as_deref()
                                .unwrap_or(&method_arguments),
                            &[],
                            &[],
                        ) {
                            availability_failure.get_or_insert(unavailable);
                            continue;
                        }
                        let return_type = match self.constructed_type(
                            name,
                            Vec::new(),
                            &bracket,
                            &origin_bindings,
                        ) {
                            Ok(constructed) => constructed,
                            Err(failure) => {
                                origin_failure = Some(failure);
                                continue;
                            }
                        };
                        matches.push(MethodCallResolution {
                            conversion_score: scored.rank,
                            simd_erasures: scored.simd_erasures,
                            slots: scored.slots,
                            positional_overflow: scored.positional_overflow,
                            keyword_overflow: scored.keyword_overflow,
                            variadic_element: variadic,
                            variadic_convention: sig.variadic_convention,
                            variadic_name: sig.variadic_name.clone(),
                            keyword_element: kw_variadic,
                            conventions: sig.conventions.clone(),
                            self_convention: sig.self_convention,
                            return_type,
                            result_adapter: None,
                            raises: sig.raises,
                            error,
                            mutates_receiver: false,
                            consumes_receiver: false,
                            lowered_name: Some(selected_method_symbol(
                                name,
                                "__init__",
                                sig,
                                self.self_instance_ty(name).as_ref(),
                            )),
                            self_ref: None,
                            ref_params: sig.ref_params.clone(),
                            ref_return: None,
                            param_types: params,
                            param_decls: sig.declared.clone(),
                            instantiation,
                            declared_instantiation,
                            parameter_names: sig.names.clone(),
                            view_return_interior: sig.view_return_interior.clone(),
                            view_return: Vec::new(),
                            declared_return: None,
                            declared_params: sig.params.clone(),
                            nested_origins: sig.nested_origins,
                            bracket_attributes,
                            refined_bound: None,
                        });
                    }
                }
                let selected =
                    select_method_overload("__init__", matches, None).map_err(|kind| {
                        constructor_miss(name, kind, origin_failure.as_ref(), availability_failure)
                    })?;
                if let Some(target) = &selected.lowered_name {
                    self.record_at(span.clone()).overload_target = Some(target.clone());
                }
                // The own list is no bracket of the construction: its
                // arguments reach MIR in the recorded instantiation alone.
                self.record_declared_attributes(span.clone(), &bracket_attributes);
                self.record_construction_instantiation(
                    span,
                    name,
                    (&info.params, param_args),
                    &selected.param_decls,
                    (
                        selected.instantiation.as_deref().unwrap_or_default(),
                        selected
                            .declared_instantiation
                            .as_deref()
                            .unwrap_or_default(),
                    ),
                );
                self.record_selected_method_conversions("__init__", &selected, args, kwargs)?;
                // Constructor calls use the same reference-parameter handles as
                // ordinary calls. Record their retained caller places after
                // overload selection so MIR does not have to inspect the
                // constructor declaration (and rejected candidates cannot leak
                // facts into the selected call).
                self.record_constructor_call(
                    span,
                    name,
                    (
                        &ConstructorBinding {
                            slots: &selected.slots,
                            conventions: &selected.conventions,
                            ref_params: &selected.ref_params,
                            collected: selected.gathered_arguments(),
                            raises: selected.raises,
                            error: selected.error.as_ref(),
                            exclusivity: ConstructorExclusivity {
                                callee: selected.return_type.to_string(),
                                parameter_names: &selected.parameter_names,
                                declared: selected.declared_params.clone(),
                                bound: selected.param_types.clone(),
                                nested_origins: selected.nested_origins,
                                gathered: self.method_collected_arguments(&selected, args),
                            },
                        },
                        Some(ConstructedInstance {
                            instance: &selected.return_type,
                            own: &selected.param_decls,
                            own_declared: selected
                                .declared_instantiation
                                .as_deref()
                                .or(selected.instantiation.as_deref())
                                .unwrap_or_default(),
                            call_slots: None,
                        }),
                    ),
                    args,
                    kwargs,
                )?;
                for (index, slot) in selected.slots.iter().enumerate() {
                    let Some(Some(ArgConvention::Var | ArgConvention::Deinit)) =
                        selected.conventions.get(index)
                    else {
                        continue;
                    };
                    let argument = match slot {
                        ArgSlot::Positional(position) => &args[*position],
                        ArgSlot::Keyword(position) => &kwargs[*position].value,
                        ArgSlot::Default => continue,
                    };
                    // Contextual, against the slot this argument fills, as
                    // `record_selected_method_conversions` just typed it.
                    // Inferring bare here re-records the argument's
                    // construction from scratch, and an occurrence holds one:
                    // a display argument that had just resolved to its
                    // parameter's collection (a `List[Int]` parameter's) would
                    // be overwritten by the display's own default (an `Array`
                    // literal), so a `var` or `deinit` parameter would receive
                    // — and a field then store — an `Array` where a `List` was
                    // declared.
                    let ty = match selected.param_types.get(index) {
                        Some(expected) => self.infer_with_expected(argument, expected, true)?,
                        None => self.infer(argument)?,
                    };
                    self.check_consuming_as(
                        argument,
                        &ty,
                        &format!("argument {} to '{name}'", index + 1),
                        super::traits::ConsumeKind::Forward,
                    )?;
                }
                self.check_consuming_collected(
                    selected.variadic_convention == Some(ArgConvention::Var),
                    &selected.positional_overflow,
                    args,
                    &format!("'{name}'"),
                )?;
                return Ok(selected.return_type);
            }
            // A surplus positional argument falls through to the slot
            // matcher below, which refuses it; this path zips arguments with
            // parameters and would drop it.
            if sigs.len() == 1
                && kwargs.is_empty()
                && sigs[0].variadic.is_none()
                && sigs[0].refined_self.is_none()
                && args.len() <= sigs[0].params.len()
            {
                let sig = &sigs[0];
                let params = sig.params.clone();
                let decls = info.decls().into_owned();
                let explicit = &bracket.explicit;
                let bound_slots: Vec<(usize, &Expr, &Ty)> = args
                    .iter()
                    .zip(&params)
                    .enumerate()
                    .map(|(index, (expression, pattern))| (index, expression, pattern))
                    .collect();
                let solved = args
                    .iter()
                    .zip(&params)
                    .map(|(argument, pattern)| {
                        self.solving_argument_ty(argument, pattern, &decls, &argument_subst)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let arg_tys = self.bound_construction_arguments(name, sig, &bound_slots, solved)?;
                Self::reject_unconstrained_pack(name, &decls, param_args, constructed, &params)?;
                let (solve_patterns, solve_actuals) = self.reference_solve_pairs(
                    (sig, &info.params),
                    &bound_slots,
                    &params,
                    &arg_tys,
                );
                let (mut instance_patterns, mut instance_actuals) = self.constructed_unification(
                    name,
                    constructed,
                    &solve_patterns,
                    &solve_actuals,
                );
                // A struct binder named only in a callable-bounded
                // parameter's contract solves from the callable bound to it.
                let (contracts, callables): (Vec<_>, Vec<_>) = self
                    .callable_bound_solve_pairs(&solve_patterns, &solve_actuals)
                    .unzip();
                instance_patterns.extend(contracts);
                instance_actuals.extend(callables);
                let BoundParameters {
                    mut subst,
                    arguments: tyargs,
                    attributes,
                    ..
                } = self.resolve_explicit_use_params(
                    name,
                    &info.params,
                    (param_args, explicit),
                    &instance_patterns,
                    &instance_actuals,
                )?;
                self.record_declared_attributes(span.clone(), &attributes);
                if let Some(specialized) =
                    self.finish_variadic_construction(span, name, param_args, &tyargs, args, kwargs)
                {
                    return specialized;
                }
                unify_through_callable_bounds(self, &sig.decls(), &mut subst)?;
                if let Some(unavailable) =
                    self.unavailable_constructor(name, sig, &[], &decls, &tyargs)
                {
                    return Err(unavailable);
                }
                let pointer_origins = self.bind_constructor_origins(
                    name,
                    "__init__",
                    &info.params,
                    sig,
                    &bound_slots,
                    &arg_tys,
                    bracket.application(&[]),
                )?;
                self.record_at(span.clone()).overload_target = Some(selected_method_symbol(
                    name,
                    "__init__",
                    sig,
                    self.self_instance_ty(name).as_ref(),
                ));
                // Each origin's `mut=` binder takes the mutability its bound
                // origin decides, as upstream binds every declared parameter.
                let mut values = solved_value_bindings(&decls, &tyargs);
                values.extend(self.own_mutability_values(&info.params, &pointer_origins));
                let struct_subst = struct_binders_only(&subst, sig);
                // The struct's own origin binders are bound before its type
                // parameters, so an argument type's binder of the same slot
                // number (an enclosing clone's) stays as it is.
                let struct_bound = params
                    .iter()
                    .take(args.len())
                    .map(|pty| {
                        self.constructor_parameter_ty(
                            &pointer_origins.substitute(&expand_bound_pack(pty, &decls, &tyargs)),
                            &struct_subst,
                            &values,
                        )
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let (own_patterns, own_actuals) = self.reference_solve_pairs(
                    (sig, &info.params),
                    &bound_slots,
                    &struct_bound,
                    &arg_tys,
                );
                let own = self.solve_constructor_own_params(
                    name,
                    sig,
                    (&own_args, &struct_subst),
                    (&sig.names, own_patterns.into_iter().zip(own_actuals)),
                )?;
                self.record_construction_instantiation(
                    span,
                    name,
                    (&info.params, param_args),
                    &sig.declared,
                    (
                        &tyargs
                            .iter()
                            .cloned()
                            .chain(own.arguments.clone())
                            .collect::<Vec<_>>(),
                        &own.declared,
                    ),
                );
                let mut bound = Vec::with_capacity(args.len());
                for (i, pty) in struct_bound.iter().enumerate() {
                    let expected = own.apply(self, pty)?;
                    // Checked against its solved parameter, last: a display
                    // argument constructs that parameter's collection.
                    let actual = self
                        .infer_with_expected(&args[i], &expected, true)
                        .map_err(|error| {
                            let display = match &args[i].kind {
                                ExprKind::ListLit(_) => "list literal",
                                ExprKind::BraceLit(_) => "dictionary or set literal",
                                _ => return error,
                            };
                            TypeError::TypeMismatch {
                                expected: expected.to_string(),
                                found: display.to_string(),
                                context: format!(
                                    "argument '{}' to '{name}.__init__'",
                                    sig.names[i]
                                ),
                            }
                        })?;
                    if self.coerces_by_origins(&actual, &expected) {
                        // A literal argument materializes to the solved
                        // parameter type exactly as it does for a non-generic
                        // constructor (`Box[Float64](2.5)` stores a Float64,
                        // not the exact literal).
                        self.record_literal_materializations(&args[i], &actual, &expected)?;
                    } else if !self.record_constructor_argument(&args[i], &actual, &expected)? {
                        return Err(TypeError::TypeMismatch {
                            expected: expected.to_string(),
                            found: actual.to_string(),
                            context: format!("argument {} to '{}.__init__'", i + 1, name),
                        });
                    }
                    if let Some(Some(ArgConvention::Var | ArgConvention::Deinit)) =
                        sig.conventions.get(i)
                    {
                        self.check_consuming_as(
                            &args[i],
                            &actual,
                            &format!("argument {} to '{}'", i + 1, name),
                            super::traits::ConsumeKind::Forward,
                        )?;
                    }
                    bound.push(expected);
                }
                let slots = (0..args.len()).map(ArgSlot::Positional).collect::<Vec<_>>();
                let constructed =
                    self.constructed_type(name, tyargs, &bracket, &pointer_origins)?;
                let exclusivity = ConstructorExclusivity {
                    callee: constructed.to_string(),
                    parameter_names: &sig.names,
                    declared: params
                        .iter()
                        .map(|parameter| pointer_origins.substitute(parameter))
                        .collect(),
                    bound,
                    nested_origins: sig.nested_origins,
                    gathered: self.signature_collected_arguments(sig, &[], args, |element| {
                        Ok(element.clone())
                    }),
                };
                let error = sig
                    .error
                    .as_ref()
                    .map(|error| {
                        self.constructor_parameter_ty(
                            &pointer_origins.substitute(error),
                            &struct_subst,
                            &values,
                        )
                        .and_then(|error| own.apply(self, &error))
                    })
                    .transpose()?;
                self.record_constructor_call(
                    span,
                    name,
                    (
                        &ConstructorBinding {
                            error: error.as_ref(),
                            ..ConstructorBinding::of_signature(sig, &slots, &[], exclusivity)
                        },
                        Some(ConstructedInstance {
                            instance: &constructed,
                            own: &sig.declared,
                            own_declared: &own.declared,
                            call_slots: None,
                        }),
                    ),
                    args,
                    kwargs,
                )?;
                return Ok(constructed);
            }
            let decls = info.decls().into_owned();
            let explicit = &bracket.explicit;
            let keyword_names: Vec<&str> = kwargs.iter().map(|k| k.name.as_str()).collect();
            // Map arguments (positional and keyword) to each candidate's
            // parameter slots with the shared structural matcher, then solve
            // the struct's generic parameters from the bound slots.
            let mut matches = Vec::new();
            // The reason the last candidate failed its origin binding, so a
            // call that matches no constructor because of an explicit-origin
            // or pointer-permission mismatch reports that, not a bare miss.
            let mut origin_failure: Option<TypeError> = None;
            // The first candidate whose struct-parameter bound the arguments
            // violate (`Dict[Key, Int]` over a non-`Hashable` key), so the
            // miss names the bound instead of a bare "no overload".
            let mut bound_failure: Option<TypeError> = None;
            // The availability clause of the first candidate the arguments
            // would have selected.
            let mut availability_failure: Option<TypeError> = None;
            for sig in sigs {
                let Ok(matched) = mojito_ast::call::match_call_slots(
                    &sig.names,
                    &sig.required,
                    sig.positional_only,
                    sig.keyword_only,
                    args.len(),
                    &keyword_names,
                    mojito_ast::call::CallVariadics {
                        positional: sig.variadic.is_some(),
                        keyword: sig.kw_variadic.is_some(),
                    },
                ) else {
                    continue;
                };
                // Keyword collectors (`**kwargs`) are not an explicit-call
                // surface yet. A positional `*values` collector IS: overflow
                // arguments bind to the variadic element so they type-check and
                // feed generic inference (a bare `Bag(1, 2)` solves `T`).
                if !matched.keyword_overflow.is_empty() {
                    continue;
                }
                let forwarded = match self.constructor_forwarded_pack(name, sig, args, &matched) {
                    Ok(forwarded) => forwarded,
                    Err(failure) => {
                        bound_failure = bound_failure.or(failure);
                        continue;
                    }
                };
                let mut bound: Vec<(&Expr, Ty, Option<ArgConvention>)> = Vec::new();
                let mut bound_names: Vec<String> = Vec::new();
                let mut bound_slots: Vec<(usize, &Expr, &Ty)> = Vec::new();
                for (index, slot) in matched.slots.iter().enumerate() {
                    let expression = match slot {
                        ArgSlot::Positional(position) => &args[*position],
                        ArgSlot::Keyword(position) => &kwargs[*position].value,
                        ArgSlot::Default => continue,
                    };
                    bound_slots.push((index, expression, &sig.params[index]));
                    bound_names.push(sig.names[index].clone());
                    bound.push((
                        expression,
                        sig.params[index].clone(),
                        sig.conventions.get(index).copied().flatten(),
                    ));
                }
                if let Some(element) = sig.variadic.as_ref() {
                    // Each overflow argument scores against the variadic element
                    // (its convention is applied at the `^` transfer site, not
                    // here — mirroring the `decls.is_empty()` variadic path).
                    for position in &matched.positional_overflow {
                        bound.push((&args[*position], element.clone(), None));
                        bound_names.push(sig.variadic_name.clone().unwrap_or_default());
                    }
                }
                // The forwarded pack is the one overflow argument, so the
                // last bound.
                let forwarded_index = forwarded.as_ref().map(|_| bound.len() - 1);
                if let Some(index) = forwarded_index {
                    bound_names.remove(index);
                }
                let solved = bound
                    .iter()
                    .enumerate()
                    .map(|(index, (expression, pattern, _))| match &forwarded {
                        Some(actual) if Some(index) == forwarded_index => Ok(actual.clone()),
                        _ => self.solving_argument_ty(expression, pattern, &decls, &argument_subst),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                // A run-time function value at a `def(...)` bound fails the
                // candidate, as at the pin.
                let arg_tys =
                    match self.bound_construction_arguments(name, sig, &bound_slots, solved) {
                        Ok(arg_tys) => arg_tys,
                        Err(error) => {
                            bound_failure.get_or_insert(error);
                            continue;
                        }
                    };
                let patterns: Vec<Ty> = bound
                    .iter()
                    .map(|(_, pattern, _)| pattern.clone())
                    .collect();
                let (solve_patterns, solve_actuals) = self.reference_solve_pairs(
                    (sig, &info.params),
                    &bound_slots,
                    &patterns,
                    &arg_tys,
                );
                let (mut instance_patterns, mut instance_actuals) = self.constructed_unification(
                    name,
                    constructed,
                    &solve_patterns,
                    &solve_actuals,
                );
                // A struct binder named only in a callable-bounded
                // parameter's contract (`fill_with: Some[def(Int) ->
                // Self.T]`) solves from the callable bound to it.
                let (contracts, callables): (Vec<_>, Vec<_>) = self
                    .callable_bound_solve_pairs(&solve_patterns, &solve_actuals)
                    .unzip();
                instance_patterns.extend(contracts);
                instance_actuals.extend(callables);
                let mut refined_own = None;
                let resolved_use = Self::reject_unconstrained_pack(
                    name,
                    &decls,
                    param_args,
                    constructed,
                    &patterns,
                )
                .and_then(|()| match &sig.refined_self {
                    Some(refined) => {
                        let bound = solve_patterns
                            .iter()
                            .zip(&solve_actuals)
                            .enumerate()
                            .filter(|(index, _)| Some(*index) != forwarded_index)
                            .map(|(_, (pattern, actual))| (pattern.clone(), actual.clone()))
                            .collect::<Vec<_>>();
                        // A call passing the `__list_literal__` marker binds
                        // `__literal_size__` to its positional count.
                        let literal_size = kwargs
                            .iter()
                            .any(|kwarg| kwarg.name == "__list_literal__")
                            .then_some(args.len());
                        self.solve_refined_construction(
                            name,
                            (sig, &own_args),
                            refined,
                            param_args,
                            constructed,
                            (&bound, literal_size),
                        )
                        .map(|(parameters, own)| {
                            refined_own = Some(own);
                            parameters
                        })
                    }
                    None => self.resolve_explicit_use_params(
                        name,
                        &info.params,
                        (param_args, explicit),
                        &instance_patterns,
                        &instance_actuals,
                    ),
                });
                // A value spelled where the struct takes a type
                // (`Tuple[Int, Tuple[3]]()`), a value of the wrong type for a
                // value parameter (`FloatLiteral[(2).value]()`), or a
                // run-time value in its brackets (`SIMD[y, 1](3)`), is wrong
                // whichever constructor the arguments select.
                match &resolved_use {
                    Err(
                        error @ TypeError::TypeMismatch {
                            expected,
                            found,
                            context,
                        },
                    ) if expected == "a type" && found == "a value"
                        || context.starts_with("value parameter '") =>
                    {
                        return Err(error.clone());
                    }
                    Err(error @ TypeError::DynamicParameterValue) => return Err(error.clone()),
                    _ => {}
                }
                if let Err(error) = &resolved_use
                    && (sig.refined_self.is_some()
                        || matches!(
                            error,
                            TypeError::TraitNotSatisfied { .. }
                                | TypeError::CannotInferTypeParam { .. }
                                | TypeError::UnresolvedArgumentParameter { .. }
                                | TypeError::ParametricRuntimeClosure { .. }
                        ))
                    && bound_failure.is_none()
                {
                    bound_failure = Some(error.clone());
                }
                if let Ok(BoundParameters {
                    subst,
                    arguments: tyargs,
                    attributes,
                    ..
                }) = resolved_use
                {
                    self.record_declared_attributes(span.clone(), &attributes);
                    // A refined initializer's own origin binders its
                    // explicit `T.__init__[ks]` list bound.
                    let own_origins: Vec<_> = refined_own
                        .iter()
                        .flat_map(|own| &own.bracket)
                        .map(|(id, origin)| (*id, origin.clone()))
                        .collect();
                    let pointer_origins = match self.bind_constructor_origins(
                        name,
                        "__init__",
                        &info.params,
                        sig,
                        &bound_slots,
                        &arg_tys[..bound_slots.len()],
                        bracket.application(&own_origins),
                    ) {
                        Ok(bindings) => bindings,
                        Err(error) => {
                            origin_failure = Some(error);
                            continue;
                        }
                    };
                    // The struct's binders only: the constructor's own are
                    // solved apart, against these. Each origin's `mut=`
                    // binder takes the mutability its bound origin decides.
                    let mut values = solved_value_bindings(&decls, &tyargs);
                    values.extend(self.own_mutability_values(&info.params, &pointer_origins));
                    let bindings = AssocBindings {
                        types: struct_binders_only(&subst, sig),
                        values,
                        ids: mojito_types::param_expr::ParamBindings::new(),
                        origins: HashMap::new(),
                    };
                    let own = match refined_own.take().map_or_else(
                        || {
                            let own_patterns: Vec<Ty> = patterns
                                .iter()
                                .map(|pattern| {
                                    self.resolve_assoc_ty(&substitute_assoc(pattern, &bindings))
                                })
                                .collect();
                            let (own_patterns, own_actuals) = self.reference_solve_pairs(
                                (sig, &info.params),
                                &bound_slots,
                                &own_patterns,
                                &arg_tys,
                            );
                            self.solve_constructor_own_params(
                                name,
                                sig,
                                (&own_args, &bindings.types),
                                (
                                    &bound_names,
                                    own_patterns
                                        .into_iter()
                                        .zip(own_actuals)
                                        .enumerate()
                                        .filter(|(index, _)| Some(*index) != forwarded_index)
                                        .map(|(_, pair)| pair),
                                ),
                            )
                        },
                        Ok,
                    ) {
                        Ok(own) => own,
                        Err(error) => {
                            bound_failure.get_or_insert(error);
                            continue;
                        }
                    };
                    // The error an initializer generic over it (`raises E`)
                    // raises at this construction, its own binders solved.
                    let Ok(error) = sig
                        .error
                        .as_ref()
                        .map(|error| {
                            own.apply(
                                self,
                                &self.resolve_assoc_ty(&substitute_assoc(
                                    &pointer_origins.substitute(error),
                                    &bindings,
                                )),
                            )
                        })
                        .transpose()
                    else {
                        continue;
                    };
                    let (mut score, mut simd_erasures) = (0, 0);
                    let mut ok = true;
                    let mut expected_tys = Vec::with_capacity(bound.len());
                    // The k-th argument a `*args: *Self.Ts` collector took
                    // is expected at the k-th element of the pack it solved;
                    // a regular slot's pattern expands its spreads of the
                    // solved pack. A collector over an explicitly bound pack
                    // (`Bag[Int, String](1)`) must take exactly its elements.
                    let pack_elements = bound_pack_elements(&decls, &tyargs);
                    if !collector_takes_bound_pack(
                        sig,
                        pack_elements.as_ref(),
                        matched.positional_overflow.len(),
                    ) {
                        continue;
                    }
                    for (index, pty) in patterns
                        .iter()
                        .enumerate()
                        .filter(|(index, _)| Some(*index) != forwarded_index)
                    {
                        let expected = index
                            .checked_sub(bound_slots.len())
                            .filter(|_| {
                                mojito_types::types::pack_spread(std::slice::from_ref(pty))
                                    .is_some()
                            })
                            .and_then(|position| {
                                pack_elements
                                    .as_ref()
                                    .and_then(|(_, elements)| elements.get(position))
                            })
                            .cloned()
                            .map_or_else(
                                || {
                                    own.apply(
                                        self,
                                        &self.resolve_assoc_ty(&substitute_assoc(
                                            &pointer_origins.substitute(&expand_bound_pack(
                                                pty, &decls, &tyargs,
                                            )),
                                            &bindings,
                                        )),
                                    )
                                },
                                Ok,
                            )?;
                        // Scored against the solved parameter, as the
                        // commit below checks it: a display argument is that
                        // parameter's collection.
                        let Ok(actual) = self.infer_with_expected(bound[index].0, &expected, false)
                        else {
                            ok = false;
                            break;
                        };
                        simd_erasures += usize::from(
                            matches!(pty.kind(), TyKind::Param { .. })
                                && mojito_types::types::simd_shape(&actual).is_some(),
                        );
                        let Some(cost) = self.construction_argument_cost(&actual, &expected)?
                        else {
                            ok = false;
                            break;
                        };
                        score += cost;
                        expected_tys.push((index, expected));
                    }
                    if ok
                        && let Some(unavailable) =
                            self.unavailable_constructor(name, sig, &own.declared, &decls, &tyargs)
                    {
                        availability_failure.get_or_insert(unavailable);
                        continue;
                    }
                    if ok {
                        // An initializer's own compile-time parameters rank it
                        // exactly as a free function's do: at equal conversion
                        // cost the shorter parameter signature wins, so
                        // `Int8(Float64(3.9))` selects the `[other_dtype]` cast
                        // over `[T: Intable, target_dtype]`, and a variadic
                        // candidate loses to a fixed-arity one. The implicit
                        // copies a place costs a `var` parameter count here too,
                        // so `C[Int](s)` ranks as `C(s)` does; this path has no
                        // trivially-register-passable classification, so the
                        // binding's variadic tie-breaks stay out of it.
                        let mut binding = ArgumentBinding::new(None);
                        for (expression, _, convention) in &bound {
                            binding.bind(*convention, false, expression);
                        }
                        let rank = overload_rank(
                            score,
                            sig.variadic.is_some(),
                            baked_decl_count(&sig.decls()),
                            !decls_are_concrete(&sig.decls()),
                        ) + binding.rank();
                        matches.push(GenericConstructorMatch {
                            rank,
                            simd_erasures,
                            sig: sig.clone(),
                            tyargs,
                            own_arguments: own.arguments,
                            own_declared: own.declared,
                            error,
                            expected: expected_tys,
                            slots: matched.slots,
                            overflow: matched.positional_overflow,
                            subst,
                            pointer_origins,
                        });
                    }
                }
            }
            let best = matches.iter().map(|candidate| candidate.rank).min();
            if let Some(best) = best {
                let mut best_matches = matches
                    .into_iter()
                    .filter(|candidate| candidate.rank == best)
                    .collect::<Vec<_>>();
                // The `SIMD`-pattern tie-break of `select_callable_overload`,
                // for initializers: `Float64(2.5)` selects
                // `__init__(out self, value: FloatLiteral)` beside
                // `__init__[T: Floatable, //](out self: Float64, value: T)`.
                let fewest_erasures = best_matches
                    .iter()
                    .map(|candidate| candidate.simd_erasures)
                    .min()
                    .unwrap_or(0);
                best_matches.retain(|candidate| candidate.simd_erasures == fewest_erasures);
                if best_matches.len() != 1 {
                    return Err(TypeError::BadCall {
                        func: name.to_string(),
                        reason: "ambiguous overloaded constructor call".to_string(),
                    });
                }
                let GenericConstructorMatch {
                    sig,
                    tyargs,
                    own_arguments,
                    own_declared,
                    error,
                    expected,
                    slots,
                    overflow,
                    mut subst,
                    pointer_origins,
                    ..
                } = best_matches.remove(0);
                unify_through_callable_bounds(self, &sig.decls(), &mut subst)?;
                if let Some(specialized) =
                    self.finish_variadic_construction(span, name, param_args, &tyargs, args, kwargs)
                {
                    return specialized;
                }
                // Rebuild the packed bound used during scoring: regular slots in
                // slot order (skipping defaults), then variadic overflow. The
                // `expected` indices address into this same layout, and each
                // entry names its argument as the call spells it.
                let mut bound: Vec<(&Expr, Option<ArgConvention>, String)> = slots
                    .iter()
                    .enumerate()
                    .filter_map(|(index, slot)| {
                        let (expression, argument) = match slot {
                            ArgSlot::Positional(position) => {
                                (&args[*position], format!("argument {}", position + 1))
                            }
                            ArgSlot::Keyword(position) => (
                                &kwargs[*position].value,
                                format!("argument '{}'", kwargs[*position].name),
                            ),
                            ArgSlot::Default => return None,
                        };
                        Some((
                            expression,
                            sig.conventions.get(index).copied().flatten(),
                            argument,
                        ))
                    })
                    .collect();
                // A forwarded pack was bound whole while scoring, its
                // ownership checked there.
                bound.extend(
                    overflow
                        .iter()
                        .map(|position| (&args[*position], position))
                        .filter(|(argument, _)| self.forwarded_pack(argument).is_none())
                        .map(|(argument, position)| {
                            (
                                argument,
                                sig.variadic_convention,
                                format!("argument {}", position + 1),
                            )
                        }),
                );
                // Each argument's last inference is the contextual one against
                // its solved parameter, so a display keeps that collection.
                for (index, expected) in &expected {
                    let Some((expression, convention, argument)) = bound.get(*index) else {
                        continue;
                    };
                    let actual = self.infer_with_expected(expression, expected, true)?;
                    if self.coerces_by_origins(&actual, expected) {
                        self.record_literal_materializations(expression, &actual, expected)?;
                    } else if !self.record_implicit_conversion(expression, &actual, expected)? {
                        return Err(TypeError::TypeMismatch {
                            expected: expected.to_string(),
                            found: actual.to_string(),
                            context: format!("{argument} to '{name}.__init__'"),
                        });
                    }
                    if let Some(ArgConvention::Var | ArgConvention::Deinit) = convention {
                        self.check_consuming_as(
                            expression,
                            &actual,
                            &format!("{argument} to '{name}'"),
                            super::traits::ConsumeKind::Forward,
                        )?;
                    }
                }
                // The template overload the source spelled.
                self.record_at(span.clone()).overload_target = Some(selected_method_symbol(
                    name,
                    "__init__",
                    &sig,
                    self.self_instance_ty(name).as_ref(),
                ));
                self.record_construction_instantiation(
                    span,
                    name,
                    (&info.params, param_args),
                    &sig.declared,
                    (
                        &tyargs
                            .iter()
                            .cloned()
                            .chain(own_arguments)
                            .collect::<Vec<_>>(),
                        &own_declared,
                    ),
                );
                // `expected` addresses the packed layout: the non-default
                // slots in order, then the gathered arguments.
                let expected_at = |packed: usize| {
                    expected
                        .iter()
                        .find(|(index, _)| *index == packed)
                        .map(|(_, ty)| ty.clone())
                };
                let mut packed = 0;
                let bound_params = slots
                    .iter()
                    .enumerate()
                    .map(|(index, slot)| {
                        if matches!(slot, ArgSlot::Default) {
                            return sig.params[index].clone();
                        }
                        packed += 1;
                        expected_at(packed - 1).unwrap_or_else(|| sig.params[index].clone())
                    })
                    .collect();
                let gathered = overflow
                    .iter()
                    .copied()
                    .filter(|position| self.forwarded_pack(&args[*position]).is_none())
                    .collect::<Vec<_>>();
                // A homogeneous collector binds every gathered argument to
                // the one solved element.
                let resolve =
                    |element: &Ty| Ok(expected_at(packed).unwrap_or_else(|| element.clone()));
                let constructed =
                    self.constructed_type(name, tyargs, &bracket, &pointer_origins)?;
                let exclusivity = ConstructorExclusivity {
                    callee: constructed.to_string(),
                    parameter_names: &sig.names,
                    declared: sig
                        .params
                        .iter()
                        .map(|parameter| pointer_origins.substitute(parameter))
                        .collect(),
                    bound: bound_params,
                    nested_origins: sig.nested_origins,
                    gathered: self.signature_collected_arguments(&sig, &gathered, args, resolve),
                };
                self.record_constructor_call(
                    span,
                    name,
                    (
                        &ConstructorBinding {
                            error: error.as_ref(),
                            ..ConstructorBinding::of_signature(&sig, &slots, &overflow, exclusivity)
                        },
                        Some(ConstructedInstance {
                            instance: &constructed,
                            own: &sig.declared,
                            own_declared: &own_declared,
                            call_slots: None,
                        }),
                    ),
                    args,
                    kwargs,
                )?;
                return Ok(constructed);
            }
            return Err(constructor_miss(
                name,
                OverloadSelect::NoMatch,
                bound_failure.or(origin_failure).as_ref(),
                availability_failure,
            ));
        }
        if info.methods.contains_key("__init__") {
            return Err(TypeError::ArityMismatch {
                name: name.to_string(),
                expected: info
                    .methods
                    .get("__init__")
                    .and_then(|sigs| sigs.first())
                    .map_or(0, |sig| sig.params.len()),
                got: args.len(),
            });
        }
        if !info.fieldwise_init {
            return Err(TypeError::NoConstructor(name.to_string()));
        }
        // The synthesized constructor has no parameters of its own.
        self.resolve_use_params(&format!("{name}.__init__"), &[], &own_args, &[], &[])?;
        // The synthesized constructor names its parameters after the fields:
        // keyword arguments bind by name, and the fieldwise tail below sees
        // the arguments in field order.
        let ordered: Vec<Expr>;
        let mut call_slots = None;
        let args = if kwargs.is_empty() {
            args
        } else {
            let slots;
            (ordered, slots) = fieldwise_arguments(name, info, args, kwargs)?;
            call_slots = Some(slots);
            ordered.as_slice()
        };
        let decls = info.decls().into_owned();
        let explicit = &bracket.explicit;
        let field_tys: Vec<Ty> = info.fields.iter().map(|(_, t)| t.clone()).collect();
        if field_tys.len() != args.len() {
            return Err(TypeError::ArityMismatch {
                name: name.to_string(),
                expected: field_tys.len(),
                got: args.len(),
            });
        }
        // A field of a view type naming the struct's origin binders takes
        // its argument through the view's implicit conversion, as the
        // synthesized initializer's parameter does: the argument keeps its
        // own type, converted once the field is solved, and the conversion's
        // result solves the binders ([`Self::view_conversion_actual`]).
        let own = |id| super::origins::declared_origin_binders(&info.params).any(|own| own == id);
        let conversions: Vec<Option<(Ty, Ty)>> = args
            .iter()
            .zip(&field_tys)
            .map(|(argument, field)| {
                super::origins::names_origin_binder_in(field, &own)
                    .then(|| self.infer(argument).ok())
                    .flatten()
                    .and_then(|source| {
                        self.view_conversion_actual((field, &source), argument, &info.params)
                            .map(|converted| (source, converted))
                    })
            })
            .collect();
        let arg_tys = args
            .iter()
            .zip(&field_tys)
            .zip(&conversions)
            .map(|((argument, field), conversion)| {
                if let Some((source, _)) = conversion {
                    Ok(source.clone())
                } else if self.type_contains_reference(field) {
                    self.infer_storage_value(argument, field)
                } else if matches!(field.kind(), TyKind::Func(_) | TyKind::GenericFunc(_)) {
                    // Callable fields keep uncontextualized inference: the
                    // storage rule below must still see a capturing closure's
                    // full environment rather than an adapted contract.
                    self.infer(argument)
                } else if mojito_types::types::is_symbolic(field) {
                    // A field naming the struct's binders: the argument is
                    // checked against the solved field below.
                    self.solving_argument_ty(argument, field, &decls, &argument_subst)
                } else {
                    // Contextual: a display argument checks its elements
                    // against the field's element types, so a string literal
                    // converts where a nominal String element is expected.
                    self.infer_with_expected(argument, field, true)
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        let solving_tys: Vec<Ty> = arg_tys
            .iter()
            .zip(conversions)
            .map(|(actual, conversion)| {
                conversion.map_or_else(|| actual.clone(), |(_, converted)| converted)
            })
            .collect();
        // The field types bind the origin binders the bracket leaves open
        // from the arguments.
        Self::reject_unconstrained_pack(name, &decls, param_args, constructed, &field_tys)?;
        let (instance_patterns, instance_actuals) =
            self.constructed_unification(name, constructed, &field_tys, &solving_tys);
        let BoundParameters {
            subst,
            arguments: tyargs,
            attributes,
            ..
        } = self.resolve_explicit_use_params(
            name,
            &info.params,
            (param_args, explicit),
            &instance_patterns,
            &instance_actuals,
        )?;
        self.record_declared_attributes(span.clone(), &attributes);
        if let Some(specialized) =
            self.finish_variadic_construction(span, name, param_args, &tyargs, args, &[])
        {
            return specialized;
        }
        // The construction calls the synthesized fieldwise `__init__`
        // (`CheckedProgram::synthesizes_fieldwise_constructor`), whose
        // parameters bind the field-ordered arguments by its conventions
        // (bound below, once each field's type is solved).
        self.record_at(span.clone()).overload_target = Some(format!("{name}.__init__"));
        let field_names: Vec<String> = info.fields.iter().map(|(name, _)| name.clone()).collect();
        self.record_construction_instantiation(
            span,
            name,
            (&info.params, param_args),
            &[],
            (&tyargs, &[]),
        );
        let origin_bindings =
            self.bind_fieldwise_origins(name, info, &solving_tys, &bracket.bound)?;
        // A field type names the struct's own value parameters; the resolved
        // application binds them beside its type parameters, each origin's
        // `mut=` binder to the mutability its bound origin decides, as
        // upstream binds every declared parameter of the instance.
        let mut values = solved_value_bindings(&decls, &tyargs);
        values.extend(self.own_mutability_values(&info.params, &origin_bindings));
        let bindings = AssocBindings {
            types: subst,
            values,
            ids: mojito_types::param_expr::ParamBindings::new(),
            origins: HashMap::new(),
        };
        let mut bound = Vec::with_capacity(args.len());
        for (i, (aty, fty)) in arg_tys.iter().zip(&field_tys).enumerate() {
            // Origin binders first, as for a constructor's parameters.
            let expected = self.resolve_assoc_ty(&substitute_assoc(
                &origin_bindings.substitute(&expand_bound_pack(fty, &decls, &tyargs)),
                &bindings,
            ));
            let contextual;
            let aty = if !mojito_types::types::is_symbolic(fty)
                || self.type_contains_reference(fty)
                || matches!(fty.kind(), TyKind::Func(_) | TyKind::GenericFunc(_))
            {
                aty
            } else {
                contextual = self.infer_with_expected(&args[i], &expected, true)?;
                &contextual
            };
            if Self::storage_value_coerces(aty, &expected) {
                self.record_literal_materializations(&args[i], aty, &expected)?;
            } else if !self.record_constructor_conversion(&args[i], aty, &expected)? {
                return Err(TypeError::TypeMismatch {
                    expected: expected.to_string(),
                    found: aty.to_string(),
                    context: format!("field {} of '{}'", i + 1, name),
                });
            }
            bound.push(expected);
            // A constructor stores each argument in a field by value — a consuming
            // position.
            self.check_consuming(&args[i], aty, &format!("field {} of '{}'", i + 1, name))?;
        }
        let constructed = self.constructed_type(name, tyargs, &bracket, &origin_bindings)?;
        let conventions = self.fieldwise_conventions(info);
        let slots: Vec<ArgSlot> = (0..args.len()).map(ArgSlot::Positional).collect();
        let exclusivity = ConstructorExclusivity {
            callee: constructed.to_string(),
            parameter_names: &field_names,
            declared: field_tys
                .iter()
                .map(|ty| origin_bindings.substitute(ty))
                .collect(),
            bound,
            nested_origins: NestedOrigins::AsDeclared,
            gathered: CollectedArguments::none(),
        };
        self.record_constructor_call(
            span,
            name,
            (
                &ConstructorBinding::fieldwise(&slots, &conventions, exclusivity),
                // Keyword arguments were put in field order, so the
                // contract's slots name the call's own arguments.
                Some(ConstructedInstance {
                    instance: &constructed,
                    own: &[],
                    own_declared: &[],
                    call_slots: call_slots.as_deref(),
                }),
            ),
            args,
            &[],
        )?;
        Ok(constructed)
    }

    /// The values a spread of a type list binds a pack to: one type per
    /// element once every length in the list is known, and the list itself,
    /// as the one spread type, until then.
    fn spread_pack_values(&self, operand: &Expr) -> Result<Vec<TyArg>, TypeError> {
        let list = self.type_list_operand(operand)?.ok_or_else(|| {
            TypeError::Unsupported("a spread type argument takes a pack or a type list".to_string())
        })?;
        mojito_types::types::spread_arguments(LangItem::Tuple.linked(), &list)
            .map_err(param_error)
            .map(|arguments| {
                arguments
                    .into_iter()
                    .filter(|argument| matches!(argument, TyArg::Ty(_)))
                    .collect()
            })
    }

    /// Resolve a generic use site's parameters, returning a type-parameter
    /// substitution and the full argument list (types + values) for the struct's
    /// identity. When `param_args` is non-empty the parameters are supplied
    /// explicitly (positionally), and the parameters they leave open are
    /// inferred; otherwise every parameter is inferred from
    /// `patterns`/`actuals` (a value parameter where it occupies an argument
    /// type's slot).
    pub(super) fn resolve_use_params(
        &self,
        name: &str,
        decls: &[ParamDecl],
        param_args: &[mojito_ast::ast::ParamArg],
        patterns: &[Ty],
        actuals: &[Ty],
    ) -> Result<BoundParameters, TypeError> {
        self.resolve_explicit_use_params(
            name,
            decls,
            (param_args, &ExplicitTypes::default()),
            patterns,
            actuals,
        )
    }

    /// [`Self::resolve_use_params`] of a bracket whose explicit type
    /// arguments [`Self::explicit_type_args`] already resolved: each is
    /// read back, not resolved again.
    ///
    /// `decls` is the use's whole declared list: an origin argument binds
    /// its origin binder's declared slot and comes back in
    /// [`BoundParameters::origins`], for the use to substitute into its
    /// signature, and every attribute is keyed by its declared slot.
    pub(super) fn resolve_explicit_use_params(
        &self,
        name: &str,
        decls: &[ParamDecl],
        (param_args, explicit): (&[mojito_ast::ast::ParamArg], &ExplicitTypes),
        patterns: &[Ty],
        actuals: &[Ty],
    ) -> Result<BoundParameters, TypeError> {
        if decls.is_empty() && !param_args.is_empty() {
            return Err(TypeError::WrongTypeArgCount {
                name: name.to_string(),
                expected: 0,
                got: param_args.len(),
            });
        }
        if !param_args.is_empty() {
            // A `_` the bracket spells leaves its slot to the arguments, as
            // upstream infers a construction's unbound parameter
            // (`SIMD[DType.int32, _](v)` binds the width from `v`).
            let unbound = mojito_ast::call::bracket_unbound_slots(decls, param_args)
                .ok()
                .filter(mojito_ast::call::UnboundSlots::any_open);
            return self.bind_bracket_params(
                name,
                decls,
                (param_args, explicit),
                unbound.as_ref().map(|slots| (slots, true)),
                patterns,
                actuals,
            );
        }
        self.infer_use_params(name, &ParamDecl::argument_view(decls), patterns, actuals)
    }

    /// Each compile-time value parameter of `decls` whose declared type
    /// names an origin binder, with that type and the type of the argument
    /// the bracket `param_args` binds it to: a place its argument lends the
    /// binder, as upstream unifies a parameter's type with its argument's
    /// (`_horner_evaluate[coefficients]` over `coefficients: Span[Scalar[
    /// dtype], o]`). Empty when the bracket does not fit `decls`.
    pub(super) fn bracket_origin_places(
        &self,
        name: &str,
        decls: &[ParamDecl],
        param_args: &[mojito_ast::ast::ParamArg],
    ) -> Vec<(String, Ty, Ty)> {
        if param_args.is_empty() {
            return Vec::new();
        }
        let unbound = mojito_ast::call::bracket_unbound_slots(decls, param_args)
            .ok()
            .filter(mojito_ast::call::UnboundSlots::any_open);
        let Ok(bound) = bracket_bindings(name, decls, param_args, unbound.as_ref()) else {
            return Vec::new();
        };
        decls
            .iter()
            .zip(&bound)
            .filter_map(|(decl, arguments)| {
                let declared = decl.value_element_ty()?;
                if !super::origins::names_origin_binder(declared) {
                    return None;
                }
                let (_, argument) = arguments.first()?;
                let actual = self.probe(|| self.compile_time_argument_ty(argument))?;
                Some((decl.name().to_string(), declared.clone(), actual))
            })
            .collect()
    }

    /// The type a compile-time argument `argument` checks to, inferred in
    /// the compile-time position a bracket is: what the call binds the
    /// origin binders its parameter's type names from
    /// ([`Self::bracket_origin_places`]). A borrow of a compile-time
    /// binding there is of compile-time memory, the origin the value it
    /// folds to carries.
    pub(super) fn compile_time_argument_ty(
        &self,
        argument: &mojito_ast::ast::ParamArg,
    ) -> Option<Ty> {
        match argument {
            mojito_ast::ast::ParamArg::Value(expr) => {
                let _position = self.comptime_position();
                self.infer(expr).ok()
            }
            mojito_ast::ast::ParamArg::Named { value, .. } => self.compile_time_argument_ty(value),
        }
    }

    /// [`Self::resolve_explicit_use_params`] of an empty bracket: every
    /// binder of the argument view `decls` inferred from `patterns` against
    /// `actuals`.
    fn infer_use_params(
        &self,
        name: &str,
        decls: &[ParamDecl],
        patterns: &[Ty],
        actuals: &[Ty],
    ) -> Result<BoundParameters, TypeError> {
        let mut subst: TySubst = TySubst::new();
        if decls.is_empty() {
            return Ok(BoundParameters {
                subst,
                arguments: Vec::new(),
                attributes: DeclaredAttributes::default(),
                origins: Vec::new(),
            });
        }
        // Inference: type parameters (and value parameters occupying a solved
        // argument slot, `Array[T, length]` against `Array[Int, 3]`) from the
        // argument types.
        let mut value_solutions = HashMap::new();
        for (pat, act) in patterns.iter().zip(actuals) {
            solve_value_args(pat, act, &mut value_solutions);
        }
        solve_value_binders_from_defaults(decls, &mut value_solutions);
        let concatenated = self.concatenated_packs(patterns, actuals)?;
        // The packs whose binding is the self-binding collected elements
        // leave, as distinct from an instance that forwards the pack's own
        // binder (`Self(copy=self)` in the pack's struct).
        let mut collected_packs = std::collections::HashSet::new();
        for (pat, act) in patterns.iter().zip(actuals) {
            if let TyKind::Param { binder, bounds, .. } = pat.kind()
                && binder.name.starts_with('*')
            {
                // A generic function leaving its own parameters unbound is
                // no runtime value, so it is no pack element.
                if super::is_unbound_generic_function(act) {
                    return Err(super::parametric_runtime_closure(act));
                }
                // An element binds, and meets the bounds as, the type it
                // materializes to: a literal is checked as its `Int` or
                // `String`, as upstream deduces a parameter's materialized
                // type before its bound.
                let element = self.deduced_ty(act);
                for bound in bounds {
                    if !self.conforms_to(&element, bound) {
                        return Err(TypeError::TraitNotSatisfied {
                            param: binder.name.to_string(),
                            ty: element.to_string(),
                            trait_name: bound.clone(),
                            reason: self.trait_failure_reason(&element, bound),
                        });
                    }
                }
                // A pack forwarded whole binds the callee's pack to the
                // caller's, and one concatenated with other operands to the
                // concatenation; elements bind the pack to itself and are
                // collected below.
                if let Some(list) = concatenated.get(&binder.id) {
                    subst.insert(binder.id.clone(), list.clone());
                } else if forwards_pack(act) {
                    subst
                        .entry(binder.id.clone())
                        .or_insert_with(|| act.clone());
                } else if let std::collections::hash_map::Entry::Vacant(slot) =
                    subst.entry(binder.id.clone())
                {
                    slot.insert(pat.clone());
                    collected_packs.insert(binder.id.clone());
                }
            } else if let TyKind::Param { binder, bounds, .. } = pat.kind()
                && !subst.contains_key(&binder.id)
                && self.binds_unmaterialized_literal(act, bounds)
            {
                subst.insert(binder.id.clone(), act.clone());
            } else if let TyKind::Param { binder, .. } = pat.kind()
                && let Some(bound) = subst.get(&binder.id)
                && *bound != *act
                && (self.coerces_by_origins(act, bound)
                    || self.implicit_conversion_constructor(act, bound)?.is_some())
            {
                // An earlier argument bound the parameter, and this one
                // converts to that type, as the pin binds a parameter at its
                // first argument (`select(c, 0, length)` is over `Int`, and
                // a mutable pointer after an immutable one converts to it).
            } else {
                unify(pat, act, &mut subst, &|ty: &Ty| self.deduced_ty(ty))?;
            }
        }
        self.solve_binders_from_values(decls, &mut subst, |index, declared| {
            value_solutions
                .get(decls[index].name())
                .and_then(|value| self.argument_value_ty(value, declared))
        })?;
        unify_through_callable_bounds(self, decls, &mut subst)?;
        let materialize_pack_element = |ty: &Ty| self.materialize_pack_element(ty);
        let inferred_packs: HashMap<String, Vec<Ty>> = patterns
            .iter()
            .zip(actuals)
            .filter_map(|(pattern, actual)| match pattern.kind() {
                TyKind::Param { binder, .. }
                    if binder.name.starts_with('*') && !forwards_pack(actual) =>
                {
                    Some((
                        binder.name.trim_start_matches('*').to_string(),
                        actual.clone(),
                    ))
                }
                _ => None,
            })
            .fold(HashMap::new(), |mut packs, (name, ty)| {
                packs
                    .entry(name)
                    .or_insert_with(Vec::new)
                    .push(materialize_pack_element(&ty));
                packs
            });
        let mut tyargs = Vec::with_capacity(decls.len());
        let mut value_environment = HashMap::new();
        for decl in decls {
            let typed = substituted_value_decl(decl, &subst);
            let typed =
                with_earlier_arguments(typed.as_ref().unwrap_or(decl), decls, &tyargs).or(typed);
            match typed.as_ref().unwrap_or(decl) {
                ParamDecl::Origin { .. } => {}
                ParamDecl::Value {
                    name: pname,
                    default,
                    callable_default,
                    ty,
                    ..
                } => {
                    // A pack's visible binder is its zero-sized
                    // `ParameterList` or `TypeList`, its list solved for the
                    // list binder.
                    if let (Some(list), Some(pack_value)) =
                        (ParamDecl::pack_list(decls, decl), decl.pack_value())
                    {
                        if let Some(value) = value_environment.get(list.name()).cloned() {
                            value_environment
                                .insert(pname.trim_start_matches('*').to_string(), value);
                        }
                        tyargs.push(TyArg::value(pack_value));
                        continue;
                    }
                    // A value pack's list is solved under its list
                    // binder's name, or the pack's, which its declaration
                    // spells with the `*`.
                    let pack = decl.list_pack(decls).map(ParamDecl::name);
                    if let Some(value) = value_solutions
                        .get(pname)
                        .or_else(|| value_solutions.get(pname.trim_start_matches('*')))
                        .or_else(|| pack.and_then(|pack| value_solutions.get(pack)))
                        .or_else(|| {
                            pack.and_then(|pack| value_solutions.get(pack.trim_start_matches('*')))
                        })
                    {
                        value_environment
                            .insert(pname.trim_start_matches('*').to_string(), value.clone());
                        tyargs.push(TyArg::expr(value.clone()));
                    } else if let Some(value) = default {
                        let value = default_argument(
                            &self.param_context,
                            decls,
                            value,
                            &value_environment,
                            ty,
                            pname,
                        )?;
                        if let Some(expr) = value.as_expr() {
                            value_environment
                                .insert(pname.trim_start_matches('*').to_string(), expr.clone());
                        }
                        tyargs.push(value);
                    } else if callable_default.is_some() {
                        // A later default repeating this binder
                        // (`fallback = primary`) reads the value it took.
                        let value = omitted_callable_value(
                            &self.param_context,
                            &|symbol| self.generic_function_ty(symbol),
                            (decls, decl),
                            (&value_environment, &subst),
                        );
                        if let Some(expr) = value.as_expr() {
                            value_environment
                                .insert(pname.trim_start_matches('*').to_string(), expr.clone());
                        }
                        tyargs.push(value);
                    } else {
                        let unsolved = decl.list_pack(decls).unwrap_or(decl);
                        return Err(self.unsolved_binder(name, unsolved, patterns, actuals));
                    }
                }
                typed @ ParamDecl::Type {
                    id,
                    name: pname,
                    bounds,
                    default,
                    variadic,
                    ..
                } => {
                    if *variadic {
                        // A type pack's list binder is solved under the
                        // pack's name.
                        let binder = typed.binder();
                        let pack_name = binder.name.trim_start_matches('*');
                        let argument = match subst.get(id) {
                            // A pack bound by a whole forward stands as the
                            // argument, the struct's own pack included when
                            // its instance forwards it. The binding a
                            // collected element leaves is this pack bound to
                            // itself, which spreads like a forward: its
                            // elements are below.
                            Some(pack) if forwards_pack(pack) && !collected_packs.contains(id) => {
                                TyArg::Ty(pack.clone())
                            }
                            // A concatenation of unpacked packs and other
                            // operands stands as the list it computes.
                            Some(list) if concatenated.contains_key(id) => TyArg::Ty(list.clone()),
                            // A spread of the pack in a parameter type
                            // (`storage: Tuple[*Self.Ts]`) solved it whole
                            // against the argument's element list; its
                            // elements materialize like collected ones.
                            _ => match value_solutions
                                .get(pack_name)
                                .and_then(ParamExpr::type_list_elements)
                            {
                                Some(elements) => TyArg::type_list(
                                    elements.iter().map(materialize_pack_element).collect(),
                                ),
                                None => TyArg::type_list(
                                    inferred_packs.get(pack_name).cloned().unwrap_or_default(),
                                ),
                            },
                        };
                        tyargs.push(argument);
                        continue;
                    }
                    let solved = subst
                        .get(id)
                        .cloned()
                        .or_else(|| default.clone())
                        .ok_or_else(|| self.unsolved_binder(name, decl, patterns, actuals))?;
                    subst.insert(id.clone(), solved.clone());
                    for bound in bounds {
                        if !self.conforms_to(&solved, bound) {
                            return Err(TypeError::TraitNotSatisfied {
                                param: pname.clone(),
                                ty: solved.to_string(),
                                trait_name: bound.clone(),
                                reason: self.trait_failure_reason(&solved, bound),
                            });
                        }
                    }
                    tyargs.push(TyArg::Ty(solved));
                }
            }
        }
        self.validate_callable_parameter_bounds(name, decls, &tyargs)?;
        self.validate_trait_parameter_bounds(name, decls, &tyargs)?;
        self.validate_generic_constraints(name, decls, &tyargs)?;
        Ok(BoundParameters {
            subst,
            arguments: tyargs,
            attributes: DeclaredAttributes::default(),
            origins: Vec::new(),
        })
    }

    /// [`Self::resolve_use_params`] of a bracket list that may leave
    /// parameters unbound (`Add[10, _]`, `Add[b=1, ...]`), upstream's
    /// partial `#kgen.bind_params`: each argument the list leaves unbound
    /// is `None`, with no default installed and no inference solution
    /// taken for it, beside the markers that leave it so. A list with no
    /// marker binds as [`Self::resolve_use_params`] does. The arguments are
    /// over `decls`, the whole declared list, as upstream's binding of a
    /// generator's list is: an origin binder holds the origin the list
    /// bound it to, and its `mut=` binder the mutability that origin
    /// decides; one the list leaves to inference is `None`.
    pub(super) fn resolve_partial_use_params(
        &self,
        name: &str,
        decls: &[ParamDecl],
        param_args: &[mojito_ast::ast::ParamArg],
    ) -> Result<(Vec<Option<TyArg>>, mojito_ast::call::UnboundSlots), TypeError> {
        let unbound = mojito_ast::call::bracket_unbound_slots(decls, param_args)
            .map_err(|error| error.into_type_error(name))?;
        if !unbound.any_open() {
            let bound = self.resolve_use_params(name, decls, param_args, &[], &[])?;
            let arguments = bound.arguments.into_iter().map(Some).collect();
            return Ok((
                self.declared_partial_arguments(decls, arguments, &bound.origins),
                unbound,
            ));
        }
        if let Some(decl) = decls.iter().zip(&unbound.open).find_map(|(decl, open)| {
            (open.is_some() && mojito_ast::call::CompileTimeParam::variadic(decl)).then_some(decl)
        }) {
            return Err(TypeError::Unsupported(format!(
                "leaving the pack parameter '{}' of '{name}' unbound",
                decl.name()
            )));
        }
        let bound = self.bind_bracket_params(
            name,
            decls,
            (param_args, &ExplicitTypes::default()),
            Some((&unbound, false)),
            &[],
            &[],
        )?;
        let slots = decls
            .iter()
            .zip(&unbound.open)
            .filter(|(decl, _)| decl.is_argument_binder(decls));
        let arguments = bound
            .arguments
            .into_iter()
            .zip(slots)
            .map(|(argument, (_, open))| open.is_none().then_some(argument))
            .collect();
        Ok((
            self.declared_partial_arguments(decls, arguments, &bound.origins),
            unbound,
        ))
    }

    /// `view`, a bracket's arguments over the argument view of `decls`, as
    /// arguments over `decls` itself: each origin binder the bracket bound
    /// (`origins`) at its origin and its `mut=` binder at the mutability
    /// that origin decides, and every other origin slot `None`.
    fn declared_partial_arguments(
        &self,
        decls: &[ParamDecl],
        view: Vec<Option<TyArg>>,
        origins: &[BoundOrigin],
    ) -> Vec<Option<TyArg>> {
        if !decls.iter().any(ParamDecl::is_origin) {
            return view;
        }
        let bound_origin = |id: &mojito_types::origin::OriginParamId| {
            origins
                .iter()
                .find(|bound| bound.id == *id)
                .map(|bound| bound.origin.clone())
        };
        let mut view = view.into_iter();
        decls
            .iter()
            .map(|decl| match decl {
                // A raw origin binder holds the origin its sibling binds.
                ParamDecl::Origin { origin: id, .. } => bound_origin(id)
                    .or_else(|| {
                        decl.is_raw_origin_binder(decls)
                            .then(|| ParamDecl::raw_origin_source(decls, *id))
                            .flatten()
                            .and_then(|source| bound_origin(&source))
                    })
                    .map(|origin| TyArg::origin_for(decl, origin)),
                _ if decl.is_origin_mutability_binder(decls) => {
                    let origin = bound_origin(&ParamDecl::governing_origin(decls, decl.id())?)?;
                    Some(TyArg::expr(
                        self.origin_mutability_slot(decl, &origin, None),
                    ))
                }
                _ => view.next().flatten(),
            })
            .collect()
    }

    /// The type binders of `decls` a call's bracket arguments bind
    /// explicitly, each with the type it names: an argument display solves
    /// only the binders these leave open, and the call's binder reads each
    /// resolved argument back.
    pub(super) fn explicit_type_args(
        &self,
        name: &str,
        decls: &[ParamDecl],
        param_args: &[mojito_ast::ast::ParamArg],
    ) -> Result<ExplicitTypes, TypeError> {
        self.explicit_bracket_args(name, decls, param_args, BracketUse::Call)
    }

    /// [`Self::explicit_type_args`] of a bracket applying `use_`: a struct
    /// type's ([`BracketUse::Type`]) keeps its origin arguments in the
    /// type, and must bind its origin binders
    /// ([`Self::check_struct_application`]).
    pub(super) fn explicit_bracket_args(
        &self,
        name: &str,
        decls: &[ParamDecl],
        param_args: &[mojito_ast::ast::ParamArg],
        use_: BracketUse,
    ) -> Result<ExplicitTypes, TypeError> {
        let mut explicit = ExplicitTypes::default();
        if param_args.is_empty() || decls.is_empty() {
            return Ok(explicit);
        }
        let bound = bracket_bindings(name, decls, param_args, None)?;
        explicit.set_origins(self.bound_bracket_origins(name, decls, &bound, (&explicit, use_))?);
        if let BracketUse::Type(strictness) = use_ {
            Self::check_struct_application(name, decls, &bound, strictness)?;
        }
        for (index, (decl, arguments)) in decls.iter().zip(bound).enumerate() {
            if let (
                ParamDecl::Type {
                    id,
                    variadic: false,
                    ..
                },
                [(position, argument)],
            ) = (decl, arguments.as_slice())
                && mojito_ast::call::unbound_marker(argument).is_none()
            {
                let resolved = self.resolve_param_arg(decl, argument)?;
                if let TyArg::Ty(ty) = &resolved.value {
                    explicit.subst.insert(id.clone(), ty.clone());
                }
                explicit.insert(index, *position, resolved);
            }
        }
        Ok(explicit)
    }

    /// Whether a numeric literal argument of type `literal` binds a type
    /// parameter bounded by `bounds` as itself: the pin materializes it
    /// unless the type it materializes to fails a bound its own type meets
    /// (`FloatLiteral` is `Floatable`, `Float64` is not).
    /// The error for `decl`, a binder of `name` no argument solves:
    /// upstream's unresolved-parameter conversion error when
    /// auto-parameterization declared it for an argument whose type a
    /// pattern spells (`Int` to `IntLiteral[x.value]`), else that it
    /// cannot be inferred.
    fn unsolved_binder(
        &self,
        name: &str,
        decl: &ParamDecl,
        patterns: &[Ty],
        actuals: &[Ty],
    ) -> TypeError {
        let own = std::slice::from_ref(decl);
        let binder = decl.name().trim_start_matches('*');
        patterns
            .iter()
            .zip(actuals)
            .find_map(|(pattern, actual)| {
                let (owner, arguments) = mojito_types::types::nominal_parts(pattern)?;
                let (declared, _) = self
                    .structs
                    .get(mojito_symbol::symbol::specialization_template(owner).unwrap_or(owner))?
                    .argument_binders()
                    .zip(arguments.iter())
                    .find(|(_, argument)| mentioned_binder(argument, own).is_some())?;
                let parameter = declared.name().trim_start_matches('*');
                let argument = mojito_ast::ast::auto_binder_owner(binder, parameter)?;
                let shown = format!("{argument}.{parameter}");
                Some(TypeError::UnresolvedArgumentParameter {
                    callee: name.to_string(),
                    argument: argument.to_string(),
                    from: actual.to_string(),
                    to: pattern.to_string().replace(binder, &shown),
                    parameter: shown.into(),
                })
            })
            .unwrap_or_else(|| TypeError::CannotInferTypeParam {
                name: name.to_string(),
                param: decl.name().to_string(),
            })
    }

    fn binds_unmaterialized_literal(&self, literal: &Ty, bounds: &[String]) -> bool {
        literal.kind().is_numeric_literal() && {
            let materialized = default_literal(literal);
            !bounds
                .iter()
                .all(|bound| self.conforms_to(&materialized, bound))
                && bounds.iter().all(|bound| self.conforms_to(literal, bound))
        }
    }

    /// Solve the type binders a value parameter's declared type names
    /// (`[T: AnyType, //, v: T]`) from the type of the value `value_ty`
    /// finds for it, else of its default, the way a runtime argument solves
    /// its parameter's type: a literal materializes. A later value is
    /// checked against the solution as it binds.
    fn solve_binders_from_values(
        &self,
        decls: &[ParamDecl],
        subst: &mut TySubst,
        value_ty: impl Fn(usize, &Ty) -> Option<Ty>,
    ) -> Result<(), TypeError> {
        for (index, decl) in decls.iter().enumerate() {
            let (
                ParamDecl::Value {
                    default,
                    callable_default: None,
                    ..
                },
                Some(ty),
            ) = (decl, decl.value_element_ty())
            else {
                continue;
            };
            let open: Vec<&ParamDecl> = decls
                .iter()
                .filter(|binder| {
                    matches!(binder, ParamDecl::Type { id, .. } if !subst.contains_key(id))
                        && mojito_types::types::names_binder(ty, &binder.binder())
                })
                .collect();
            if open.is_empty() {
                continue;
            }
            let Some(actual) = value_ty(index, ty).or_else(|| {
                default
                    .as_ref()
                    .and_then(|default| default.evaluate_named(&HashMap::new()).ok())
                    .and_then(|value| self.ct_value_ty(&value, ty))
            }) else {
                continue;
            };
            unify(ty, &actual, subst, &|ty: &Ty| self.deduced_ty(ty))?;
            for binder in open {
                let (ParamDecl::Type { bounds, .. }, Some(solved)) =
                    (binder, subst.get(binder.id()))
                else {
                    continue;
                };
                for bound in bounds {
                    if !self.conforms_to(solved, bound) {
                        return Err(TypeError::TraitNotSatisfied {
                            param: binder.name().to_string(),
                            ty: solved.to_string(),
                            trait_name: bound.clone(),
                            reason: self.trait_failure_reason(solved, bound),
                        });
                    }
                }
                // A compile-time string is carried as a literal, which no
                // `String`-typed read of a value the binder types
                // materializes yet; a function value whose signature
                // names the binder (`f: def(Int) thin -> R`) is a symbol.
                if !matches!(ty.kind(), TyKind::Func(_) | TyKind::GenericFunc(_))
                    && solved
                        .kind()
                        .as_non_pointer_struct()
                        .is_some_and(|(name, _)| {
                            mojito_symbol::symbol::is_stdlib_string_struct(name)
                        })
                {
                    return Err(TypeError::Unsupported(format!(
                        "value parameter '{}' typed by '{}' cannot bind a 'String' value yet",
                        decl.name().trim_start_matches('*'),
                        binder.name()
                    )));
                }
            }
        }
        Ok(())
    }

    /// Solve each open trait-valued binder a raw list parameter's element
    /// names (`values: KGENParamList[Tr]`) from the list its argument is, as
    /// upstream solves `TypeList[Ts.values]`'s `Trait` from `Ts`'s bound: a
    /// list of a trait binds that trait, a list of a trait binder in scope
    /// forwards the binder. A list whose element is no trait refining the
    /// binder's bound does not convert. `open` answers whether a binder has
    /// no explicit argument, and `value_ty` the type of a parameter's.
    fn solve_trait_binders_from_lists(
        &self,
        decls: &[ParamDecl],
        open: impl Fn(usize) -> bool,
        value_ty: impl Fn(usize, &Ty) -> Option<Ty>,
    ) -> Result<HashMap<ParamId, ParamExpr>, TypeError> {
        let mut solutions = HashMap::new();
        for (index, decl) in decls.iter().enumerate() {
            let ParamDecl::Value {
                name,
                ty,
                variadic: false,
                ..
            } = decl
            else {
                continue;
            };
            let TyKind::ParamList(element) = ty.kind() else {
                continue;
            };
            let TyKind::Dependent(dependent) = element.kind() else {
                continue;
            };
            let Some(binder) = dependent.expr().as_decl_ref() else {
                continue;
            };
            let Some((position, ParamDecl::Value { ty: binder_ty, .. })) = decls
                .iter()
                .enumerate()
                .find(|(_, sibling)| sibling.id() == &binder.id)
            else {
                continue;
            };
            let (TyKind::AnyTrait(bound), true) = (binder_ty.kind(), open(position)) else {
                continue;
            };
            if solutions.contains_key(&binder.id) {
                continue;
            }
            let Some(actual) = value_ty(index, ty) else {
                continue;
            };
            let solved = match actual.kind() {
                TyKind::ParamList(element) => mojito_types::types::trait_type_bound(element)
                    .filter(|available| self.traits_satisfy(available, bound))
                    .and_then(|_| match element.kind() {
                        TyKind::Trait(traits) => Some(
                            self.param_context
                                .trait_argument(traits.clone(), bound.clone()),
                        ),
                        TyKind::Dependent(forwarded) => {
                            Some(self.param_context.argument_node(forwarded.expr().clone()))
                        }
                        _ => None,
                    }),
                _ => None,
            };
            let solved = solved.ok_or_else(|| TypeError::ParamListConversion {
                param: name.trim_start_matches('*').to_string(),
                from: actual.to_string(),
                to: ty.to_string(),
            })?;
            solutions.insert(binder.id.clone(), solved);
        }
        Ok(solutions)
    }

    /// Solve each open trait-valued binder a generator parameter's type
    /// reads (`F` and `T` of `G: __generator_type[From: F] T`, or of `G:
    /// GT[F, T]` once `GT`'s argument folds the application) from the
    /// generator its argument is, as upstream infers a parameter from the
    /// generator type it converts to: a binder of the expected type bounded
    /// by `F` solves `F` as the argument's binder bound, and a result `T` as
    /// the argument's result trait. `open` answers whether a binder has no
    /// explicit argument.
    fn solve_trait_binders_from_generators(
        &self,
        decls: &[ParamDecl],
        bound: &[Vec<(usize, &mojito_ast::ast::ParamArg)>],
        open: impl Fn(usize) -> bool,
        solutions: &mut HashMap<ParamId, ParamExpr>,
    ) {
        let open_trait_binder = |binder: &ParamRef| {
            decls
                .iter()
                .position(|sibling| sibling.id() == &binder.id)
                .filter(|&position| open(position))
                .and_then(|position| match &decls[position] {
                    ParamDecl::Value { ty, .. } => match ty.kind() {
                        TyKind::AnyTrait(bound) => Some(bound.clone()),
                        _ => None,
                    },
                    _ => None,
                })
        };
        for (index, decl) in decls.iter().enumerate() {
            let ParamDecl::Value {
                ty,
                variadic: false,
                ..
            } = decl
            else {
                continue;
            };
            let Some(expected) = self.bound_generator_type(decls, bound, ty) else {
                continue;
            };
            let Some(actual) = self.bound_value_ty(&bound[index], ty) else {
                continue;
            };
            let (TyKind::Generator(expected), TyKind::Generator(actual)) =
                (expected.kind(), actual.kind())
            else {
                continue;
            };
            if expected.params.len() != actual.params.len() {
                continue;
            }
            let mut solve = |binder: &ParamRef, traits: Vec<String>| {
                if let Some(declared) = open_trait_binder(binder)
                    && self.traits_satisfy(&traits, &declared)
                {
                    solutions
                        .entry(binder.id.clone())
                        .or_insert_with(|| self.param_context.trait_argument(traits, declared));
                }
            };
            for (expected, actual) in expected.params.iter().zip(&actual.params) {
                if let (
                    ParamDecl::Type {
                        trait_param: Some(binder),
                        ..
                    },
                    ParamDecl::Type {
                        bounds,
                        trait_param: None,
                        ..
                    },
                ) = (expected, actual)
                {
                    solve(binder, self.binder_metatype_traits(bounds));
                }
            }
            if let (TyKind::Dependent(result), TyKind::Trait(traits)) =
                (expected.result.kind(), actual.result.kind())
                && let Some(binder) = result.expr().as_decl_ref()
            {
                solve(binder, traits.clone());
            }
        }
    }

    /// The generator type a parameter declared `ty` expects: `ty` itself, or
    /// the application of an earlier generator parameter (`GT[F, T]`)
    /// folded under the generator its bracket argument binds, its other
    /// binders left open.
    fn bound_generator_type(
        &self,
        decls: &[ParamDecl],
        bound: &[Vec<(usize, &mojito_ast::ast::ParamArg)>],
        ty: &Ty,
    ) -> Option<Ty> {
        let dependent = match ty.kind() {
            TyKind::Generator(_) => return Some(ty.clone()),
            TyKind::Dependent(dependent) => dependent,
            _ => return None,
        };
        let ParamKind::BindParams { generator, .. } = dependent.expr().kind() else {
            return None;
        };
        let binder = generator.as_decl_ref()?;
        let position = decls.iter().position(|decl| decl.id() == &binder.id)?;
        let (_, argument) = bound[position].first()?;
        let value = self
            .resolve_param_arg(&decls[position], argument)
            .ok()?
            .value;
        let context = &self.param_context;
        let mut bindings = mojito_types::param_expr::ParamBindings::new();
        bindings.bind(binder.id.clone(), context.intern(&value.value_expr()?));
        mojito_types::types::replace_parameters(context, ty, &bindings, 0).ok()
    }

    /// The type of the value the first bracket argument bound to a
    /// parameter declared `declared` spells: a forwarded value pack's element
    /// type, else the value as [`Self::resolve_param_arg`] types it.
    fn bound_value_ty(
        &self,
        arguments: &[(usize, &mojito_ast::ast::ParamArg)],
        declared: &Ty,
    ) -> Option<Ty> {
        let (_, argument) = arguments.first()?;
        if let Some(spread) = self.parameter_list_spread(argument) {
            return spread.ok().map(|(element, _)| element);
        }
        match self.value_pack_spread(argument) {
            Some(pack) => match pack.meta() {
                mojito_types::param_expr::MetaTy::ParamList(element) => element.as_value().cloned(),
                _ => None,
            },
            None => self.param_arg_value_ty(argument, declared),
        }
    }

    /// Solve each value binder a bracket argument's type determines
    /// (`g[T[n=4]()]()` over `def g[n: Int, //, t: T[n=n]]`) into
    /// `solutions`, from the arguments `bound` gives each of `decls`.
    fn solve_value_binders_from_brackets(
        &self,
        decls: &[ParamDecl],
        bound: &[Vec<(usize, &mojito_ast::ast::ParamArg)>],
        solutions: &mut HashMap<String, ParamExpr>,
    ) {
        for (decl, arguments) in decls.iter().zip(bound) {
            if let (ParamDecl::Value { .. }, Some(declared)) = (decl, decl.value_element_ty())
                && let Some(actual) = self.bound_value_ty(arguments, declared)
            {
                solve_value_args(declared, &actual, solutions);
            }
        }
    }

    /// The type of the compile-time value a bracket argument spells, typed as
    /// [`Self::resolve_param_arg`] types it against `declared`.
    fn param_arg_value_ty(
        &self,
        argument: &mojito_ast::ast::ParamArg,
        declared: &Ty,
    ) -> Option<Ty> {
        match argument {
            mojito_ast::ast::ParamArg::Value(expr) => self
                .member_value_type(expr)
                .or_else(|| {
                    self.fold_ct_expr(expr)
                        .ok()
                        .and_then(|value| self.param_expr_ty(&value, declared))
                })
                .or_else(|| self.infer(expr).ok()),
            mojito_ast::ast::ParamArg::Named { value, .. } => {
                self.param_arg_value_ty(value, declared)
            }
        }
    }

    /// `P(copy=other)`: the explicit copy constructor when the struct declares
    /// one, else the synthesized `Copyable` copy `__init__(out self, *, copy:
    /// Self)`; the result keeps the source's origin tail. When the call names
    /// its instance (`Int32(copy=x)`, `SIMD[dt, n](copy=v)`, a struct without
    /// parameters), the synthesized copy's argument converts to `Self` as any
    /// argument does (`Int(copy=7)`, `Q(copy=p)` through an `@implicit`
    /// initializer).
    fn infer_copy_construction(
        &self,
        span: &SourceSpan,
        name: &str,
        info: &StructInfo,
        constructed: Option<&Ty>,
        kwargs: &[mojito_ast::ast::KwArg],
        (param_args, bracket): (
            &[mojito_ast::ast::ParamArg],
            &super::type_resolution::StructBracket,
        ),
    ) -> Result<Ty, TypeError> {
        let sigs = info.methods.get("__copyinit__");
        let sig = sigs.and_then(|sigs| sigs.iter().find(|sig| sig.params.len() == 1));
        if sig.is_none() {
            if !info
                .conforms
                .iter()
                .any(|conformance| self.trait_implies(conformance, "Copyable"))
            {
                return Err(TypeError::BadCall {
                    func: name.to_string(),
                    reason: "no matching copy constructor".to_string(),
                });
            }
            let resolve =
                || self.resolve_struct_use_args(name, &info.decls(), param_args, &[], &[]);
            // The instance's origin tail is the one the bracket's origin
            // arguments bound (`W[Self.o](copy=self)`).
            let with_tail = |arguments: Vec<TyArg>| {
                let view = ParamDecl::instance_argument_view(&info.params, &arguments)
                    .into_owned()
                    .into_iter()
                    .take(info.decls().len());
                Self::struct_instance_type(
                    name,
                    self.place_struct_origins(
                        &info.params,
                        view,
                        bracket.origins.iter().cloned(),
                        &bracket.mutabilities,
                    ),
                )
            };
            let instance = match constructed {
                Some(instance) => Some(instance.clone()),
                None if param_args.is_empty() && info.decls().is_empty() => {
                    Some(with_tail(Vec::new()))
                }
                None if param_args.is_empty() => None,
                None => self
                    .probe(resolve)
                    .ok()
                    .map(|bound| with_tail(bound.arguments)),
            };
            if let Some(instance) = instance {
                if constructed.is_none() && !param_args.is_empty() {
                    let attributes = resolve()?.attributes;
                    self.record_declared_attributes(span.clone(), &attributes);
                }
                let found = self.copy_argument(name, &instance, &kwargs[0])?;
                self.record_read_temporary_argument(&kwargs[0].value);
                self.record_operand_convention(
                    span,
                    mojito_checked::checked::CheckedCallArgumentSource::Keyword(0),
                    None,
                    self.memory_only(&instance),
                );
                // A source already of the instance keeps its origin tail.
                return Ok(
                    if self.coerces_by_origins(&found, &instance)
                        && matches!(found.kind(), TyKind::Struct(..))
                        && !found.is_pointer()
                        && !found.is_numeric_literal()
                    {
                        found
                    } else {
                        instance
                    },
                );
            }
            let arg_ty = self.infer(&kwargs[0].value)?;
            self.record_read_temporary_argument(&kwargs[0].value);
            self.record_operand_convention(
                span,
                mojito_checked::checked::CheckedCallArgumentSource::Keyword(0),
                None,
                self.memory_only(&arg_ty),
            );
            return match nominal_parts(&arg_ty) {
                Some((actual, _)) if actual == name => Ok(arg_ty),
                _ => Err(TypeError::TypeMismatch {
                    expected: name.to_string(),
                    found: arg_ty.to_string(),
                    context: format!("argument 'copy' to '{name}.__init__'"),
                }),
            };
        }
        let sig = sig.expect("explicit copy constructor was resolved");
        let params = sig.params.clone();
        let decls = info.decls().into_owned();
        let arg_ty = self.infer(&kwargs[0].value)?;
        self.record_read_temporary_argument(&kwargs[0].value);
        self.record_operand_convention(
            span,
            mojito_checked::checked::CheckedCallArgumentSource::Keyword(0),
            None,
            self.memory_only(&arg_ty),
        );
        let BoundParameters {
            subst,
            arguments: tyargs,
            attributes,
            ..
        } = self.resolve_explicit_use_params(
            name,
            &info.params,
            (param_args, &bracket.explicit),
            &params,
            std::slice::from_ref(&arg_ty),
        )?;
        self.record_declared_attributes(span.clone(), &attributes);
        let expected = if let Some(parameter) = params.first() {
            substitute_assoc(
                parameter,
                &AssocBindings {
                    types: subst,
                    values: solved_value_bindings(&decls, &tyargs),
                    ids: mojito_types::param_expr::ParamBindings::new(),
                    origins: HashMap::new(),
                },
            )
        } else {
            Self::struct_instance_type(
                name,
                self.place_struct_origins(
                    &info.params,
                    tyargs.clone(),
                    bracket.origins.iter().cloned(),
                    &bracket.mutabilities,
                ),
            )
        };
        let own = self.solve_constructor_own_params(
            name,
            sig,
            (&[], &TySubst::new()),
            (
                &sig.names,
                std::iter::once((expected.clone(), arg_ty.clone())),
            ),
        )?;
        let expected = own.apply(self, &expected)?;
        if !self.coerces_by_origins(&arg_ty, &expected) {
            return Err(TypeError::TypeMismatch {
                expected: expected.to_string(),
                found: arg_ty.to_string(),
                context: format!("argument 'copy' to '{name}.__init__'"),
            });
        }
        self.record_at(span.clone()).overload_target = Some(selected_method_symbol(
            name,
            "__copyinit__",
            sig,
            self.self_instance_ty(name).as_ref(),
        ));
        self.record_construction_instantiation(
            span,
            name,
            (&info.params, param_args),
            &sig.declared,
            (
                &tyargs
                    .iter()
                    .cloned()
                    .chain(own.arguments)
                    .collect::<Vec<_>>(),
                &own.declared,
            ),
        );
        // A copy keeps the source's origins.
        let origins = super::StructInfo::instance_origins_or(
            nominal_parts(&arg_ty)
                .filter(|(actual, _)| *actual == name)
                .map(|_| &arg_ty),
            &bracket.origins,
        );
        Ok(Self::struct_instance_type(
            name,
            self.place_struct_origins(&info.params, tyargs, origins, &bracket.mutabilities),
        ))
    }

    /// Bind a hand-written constructor's struct origin binders named by its
    /// `Pointer[T, Self.o]` parameters from the call's arguments, as the
    /// fieldwise and generic paths do, and those its `out self` refines,
    /// and substitute the bound provenance into `params` before scoring.
    /// `patterns` are the declared parameters at the call's solved type and
    /// value arguments, the initializer's own origin binders still open:
    /// only a binder a pattern names is the struct's, since what the call
    /// bound an own binder to is the caller's origin, whose binder ids may
    /// coincide with the struct's. The inner `Err` skips the candidate:
    /// `None` when the call's slots do not fit it, `Some` with the origin
    /// failure to report when no candidate matches.
    fn bind_constructor_pointer_params(
        &self,
        name: &str,
        sig: &MethodSig,
        (params, patterns): (Vec<Ty>, &[Ty]),
        application: super::origins::StructApplication<'_>,
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<BoundConstructorParams, TypeError> {
        let struct_params = self
            .structs
            .get(name)
            .map_or_default(|info| info.params.as_slice());
        let struct_binder = |id| super::struct_origin_decl(struct_params, id).is_some();
        let own_binder =
            |id| super::origins::declared_origin_binders(&sig.declared).any(|own| own == id);
        // A parameter naming one of the binders `among`: a pointer or
        // reference over it, or a struct carrying it in its tail.
        let names_binder =
            |parameter: &Ty, among: &dyn Fn(mojito_types::origin::OriginParamId) -> bool| {
                mojito_types::types::mentions(parameter, &|candidate| match candidate.kind() {
                    pointer if let Some(reference) = pointer.pointer_lit_ref() => matches!(
                        reference.origin.uncast().projection_base(),
                        mojito_types::origin::Origin::Param(id) if among(*id)
                    ),
                    TyKind::Ref(reference) => {
                        matches!(reference.origin, mojito_types::origin::Origin::Param(id) if among(id))
                    }
                    struct_ty if let Some((_, arguments)) = struct_ty.as_non_pointer_struct() => {
                        arguments.iter().any(|argument| {
                            matches!(
                                argument,
                                TyArg::Origin(mojito_types::origin::Origin::Param(id), ..)
                                    if among(*id)
                            )
                        })
                    }
                    _ => false,
                })
            };
        let names_origin_binder = |parameter: &Ty| names_binder(parameter, &struct_binder);
        if !patterns.iter().any(names_origin_binder)
            && sig.origin_binders.iter().flatten().count() == 0
        {
            let mut bindings = ConstructorOriginBindings::default();
            return Ok(self
                .bind_refined_origins(name, sig, application, &mut bindings)
                .map(|()| (params, bindings))
                .map_err(Some));
        }
        let keyword_names: Vec<&str> = kwargs.iter().map(|k| k.name.as_str()).collect();
        let Ok(matched) = mojito_ast::call::match_call_slots(
            &sig.names,
            &sig.required,
            sig.positional_only,
            sig.keyword_only,
            args.len(),
            &keyword_names,
            mojito_ast::call::CallVariadics {
                positional: sig.variadic.is_some(),
                keyword: sig.kw_variadic.is_some(),
            },
        ) else {
            return Ok(Err(None));
        };
        let mut bound_slots: Vec<(usize, &Expr, &Ty)> = Vec::new();
        let mut arg_tys: Vec<Ty> = Vec::new();
        for (index, slot) in matched.slots.iter().enumerate() {
            let Some(pattern) = patterns.get(index).filter(|parameter| {
                names_origin_binder(parameter)
                    || matches!(sig.origin_binders.get(index), Some(Some(_)))
            }) else {
                continue;
            };
            let expression = match slot {
                ArgSlot::Positional(position) => &args[*position],
                ArgSlot::Keyword(position) => &kwargs[*position].value,
                ArgSlot::Default => continue,
            };
            arg_tys.push(self.infer(expression)?);
            bound_slots.push((index, expression, pattern));
        }
        let bindings = match self.bind_constructor_origins(
            name,
            "__init__",
            struct_params,
            sig,
            &bound_slots,
            &arg_tys,
            application,
        ) {
            Ok(bindings) => bindings,
            Err(error) => return Ok(Err(Some(error))),
        };
        // Each origin's `mut=` binder takes the mutability its bound origin
        // decides, as upstream binds every declared parameter.
        let values: HashMap<_, _> = self
            .own_mutability_values(struct_params, &bindings)
            .into_iter()
            .collect();
        // The struct's bindings go into a parameter naming the struct's
        // binders only, together with the own binders' where the pattern
        // names both, so neither is read as the other's.
        let params = params
            .iter()
            .zip(patterns)
            .map(|(parameter, pattern)| {
                let parameter = if !names_binder(pattern, &own_binder) {
                    bindings.substitute(parameter)
                } else if names_origin_binder(pattern) {
                    bindings.substitute_with(pattern, application.own)
                } else {
                    parameter.clone()
                };
                if values.is_empty() {
                    return Ok(parameter);
                }
                self.resolve_dependent_ty(
                    &parameter,
                    &DependentValues::named(&self.param_context, &values),
                )
            })
            .collect::<Result<_, _>>()?;
        Ok(Ok((params, bindings)))
    }

    /// A constructor parameter type at an application: type parameters by
    /// `subst`, and the struct's own value binders (`Scalar[Self.dt]`) by
    /// `values` — to the caller's symbolic `dt` inside a template. A member
    /// read on a bound parameter (`Box[Self.T.K]`) closes at the bound
    /// conformer, as an instance method's parameter does.
    fn constructor_parameter_ty(
        &self,
        pty: &Ty,
        subst: &TySubst,
        values: &HashMap<String, ParamExpr>,
    ) -> Result<Ty, TypeError> {
        let expected = self.resolve_assoc_ty(&substitute(pty, subst));
        if values.is_empty() {
            return Ok(expected);
        }
        self.resolve_dependent_ty(
            &expected,
            &DependentValues::named(&self.param_context, values),
        )
    }

    /// The overload cost of passing `actual` where a constructor candidate
    /// expects `expected`: none for an exact match or a function at the
    /// inflated type its `def(...)` bound took, as at the pin, one unit for a
    /// coercion, and two for an implicit conversion, so exact overloads keep
    /// winning; `None` when the argument does not convert.
    fn construction_argument_cost(
        &self,
        actual: &Ty,
        expected: &Ty,
    ) -> Result<Option<usize>, TypeError> {
        // A conditional type the scope's assumptions refine costs what its
        // selected arm does, the rebind to it being free.
        if !self.coerces_by_origins(actual, expected)
            && let Some((actual, expected)) = self.refined_conversion(actual, expected)
        {
            return self.construction_argument_cost(&actual, &expected);
        }
        if self.coerces_by_origins(actual, expected) {
            return Ok(Some(if actual == expected {
                0
            } else {
                CONVERSION_UNIT
            }));
        }
        if self.inflates_to(actual, expected) {
            return Ok(Some(0));
        }
        Ok(self
            .implicit_conversion_target(actual, expected)?
            .map(|_| 2 * CONVERSION_UNIT))
    }

    /// Record the conversion of a constructor's `argument`, typed `actual`,
    /// to its solved parameter `expected`: a function's reference at the
    /// inflated type its `def(...)` bound took, or an implicit converting
    /// constructor. `false` when neither applies.
    fn record_constructor_argument(
        &self,
        argument: &Expr,
        actual: &Ty,
        expected: &Ty,
    ) -> Result<bool, TypeError> {
        if self.inflates_to(actual, expected) {
            return self.record_implicit_conversion(argument, actual, expected);
        }
        self.record_constructor_conversion(argument, actual, expected)
    }

    /// `solved`, the solved types of a construction's arguments selecting
    /// `sig`, the first of which fill its parameters `slots`, with each
    /// function binding a `def(...)` bound at its inflated type
    /// ([`Self::callable_bound_argument`]); the collected arguments after
    /// them as solved.
    fn bound_construction_arguments(
        &self,
        name: &str,
        sig: &MethodSig,
        slots: &[(usize, &Expr, &Ty)],
        mut solved: Vec<Ty>,
    ) -> Result<Vec<Ty>, TypeError> {
        for (&(slot, expression, pattern), actual) in slots.iter().zip(solved.iter_mut()) {
            *actual = self.callable_bound_argument(
                name,
                &sig.names[slot],
                expression,
                actual.clone(),
                pattern,
            )?;
        }
        Ok(solved)
    }

    /// An `__init__`'s own compile-time parameters (`__init__[other_dtype:
    /// DType, //](out self, value: SIMD[other_dtype, Self.length])`), bound
    /// from the list an explicit `T.__init__[ks](…)` spells and solved from
    /// its arguments against its parameter types, the struct's binders
    /// `struct_subst` solves already substituted in both (`__init__[*values:
    /// Self.E]` of `T[Int, 3]` takes `Int` values). The one solve binds its
    /// whole declared list, as a method's call does
    /// ([`Self::instantiate_method_generics`]): an own origin binder from its
    /// bracket or else from the arguments' places, with its `mut=` binder.
    /// `names` names the parameters `bound` pairs, in order, for a conflict's
    /// diagnostic.
    fn solve_constructor_own_params(
        &self,
        name: &str,
        sig: &MethodSig,
        (explicit, struct_subst): (&[mojito_ast::ast::ParamArg], &TySubst),
        (names, bound): (&[String], impl Iterator<Item = (Ty, Ty)>),
    ) -> Result<OwnParameters, TypeError> {
        let initializer = format!("{name}.__init__");
        if sig.declared.is_empty() {
            return self
                .resolve_use_params(&initializer, &[], explicit, &[], &[])
                .map(|_| OwnParameters::default());
        }
        let declared = sig
            .declared
            .iter()
            .map(|decl| substituted_own_decl(decl, struct_subst))
            .collect::<Vec<_>>();
        let decls = ParamDecl::argument_view(&declared);
        let explicit_types = self.explicit_type_args(&initializer, &declared, explicit)?;
        let bracket: HashMap<_, _> = explicit_types
            .origins()
            .iter()
            .map(|bound| (bound.id, bound.origin.clone()))
            .collect();
        let binder_mutability =
            |_, origin: &mojito_types::origin::Origin| self.bound_origin_mutability(origin);
        let (patterns, actuals): (Vec<Ty>, Vec<Ty>) = bound
            .map(|(pattern, actual)| {
                (
                    super::generics::bind_struct_origins(&pattern, &bracket, &binder_mutability),
                    actual,
                )
            })
            .unzip();
        let names: Vec<String> = (0..patterns.len())
            .map(|index| names.get(index).cloned().unwrap_or_default())
            .collect();
        let super::call_inference::SolvedCall {
            bound:
                BoundParameters {
                    mut subst,
                    arguments,
                    ..
                },
            origins,
        } = self.resolve_call_params(
            &initializer,
            &declared,
            (explicit, &explicit_types),
            (&names, &patterns),
            (&actuals, &[]),
        )?;
        unify_through_callable_bounds(self, &decls, &mut subst)?;
        // Each own origin's `mut=` binder takes the value the arguments
        // carry beside the origin they bind it to, as upstream infers it
        // with the origin.
        let mut solved = HashMap::new();
        for (pattern, actual) in patterns.iter().zip(&actuals) {
            let pattern = origins
                .as_ref()
                .map_or_else(|| pattern.clone(), |origins| origins.substitute(pattern));
            super::generics::solve_value_args(&pattern, actual, &mut solved);
        }
        let mut declared_arguments =
            self.declared_call_arguments(&declared, &arguments, &bracket, origins.as_ref());
        if declared_arguments.len() == declared.len() {
            for (argument, decl) in declared_arguments.iter_mut().zip(&declared) {
                if argument.is_unsolved()
                    && decl.is_origin_mutability_binder(&declared)
                    && let Some(value) = solved.get(decl.name())
                {
                    *argument = TyArg::expr(value.clone());
                }
            }
        }
        let CallValues { values, open } =
            self.call_values((&declared, &declared_arguments), &decls, &arguments);
        Ok(OwnParameters {
            values,
            open,
            subst,
            arguments,
            declared: declared_arguments,
            bracket,
            origins,
        })
    }

    /// The struct and own parameters of a construction selecting `sig`, an
    /// initializer whose `out self` refines its result to `refined`, solved
    /// as the pin solves one: a function generic over the struct parameters
    /// the refinement leaves free and its own, whose parameter patterns have
    /// each defined struct parameter replaced by its refinement and whose
    /// result is the refinement. The bracket instance the call spells (or
    /// `constructed`, an alias's) solves the own parameters a refinement
    /// names, and must agree with every position the refinement defines.
    /// `bound` pairs each argument's solve pattern with its actual as
    /// [`Self::reference_solve_pairs`] gives them, so a `ref[o]` parameter
    /// binds `o` and its `mut=` binder from the place it lends.
    /// `literal_size` is the positional count of a call passing
    /// `__list_literal__`, which binds the initializer's own
    /// `__literal_size__` ahead of the instance and the arguments.
    fn solve_refined_construction(
        &self,
        name: &str,
        (sig, explicit): (&MethodSig, &[mojito_ast::ast::ParamArg]),
        refined: &Ty,
        param_args: &[mojito_ast::ast::ParamArg],
        constructed: Option<&Ty>,
        (bound, literal_size): (&[(Ty, Ty)], Option<usize>),
    ) -> Result<(BoundParameters, OwnParameters), TypeError> {
        let unregistered = || {
            TypeError::InvariantViolation(format!("refined initializer of unregistered '{name}'"))
        };
        let info = self.structs.get(name).ok_or_else(unregistered)?;
        let decls = &info.decls();
        let instance = self.self_instance_ty(name).ok_or_else(unregistered)?;
        let binders = mojito_types::types::nominal_parts(&instance)
            .map_or_default(|(_, arguments)| info.view_arguments(&arguments).into_owned());
        let refinement = mojito_types::types::nominal_parts(refined)
            .map_or_default(|(_, arguments)| arguments.into_owned());
        let refinement_view = info.view_arguments(&refinement).into_owned();
        let defined: Vec<bool> = decls
            .iter()
            .enumerate()
            .map(|(index, _)| binders.get(index) != refinement_view.get(index))
            .collect();
        let defining = |arguments: &[TyArg]| AssocBindings {
            types: ParamDecl::aligned_pairs(decls, arguments)
                .zip(&defined)
                .filter_map(|((decl, argument), defined)| match (decl, argument) {
                    (ParamDecl::Type { id, .. }, TyArg::Ty(ty)) if *defined => {
                        Some((id.clone(), ty.clone()))
                    }
                    _ => None,
                })
                .collect(),
            values: ParamDecl::aligned_pairs(decls, arguments)
                .zip(&defined)
                .filter_map(|((decl, argument), defined)| match (decl, argument) {
                    (ParamDecl::Value { name, .. }, TyArg::Val(value)) if *defined => {
                        Some((name.clone(), value.clone()))
                    }
                    _ => None,
                })
                .collect(),
            ids: mojito_types::param_expr::ParamBindings::new(),
            origins: HashMap::new(),
        };
        // The instance the brackets or an alias spell over the struct's
        // whole declared list, its origins included, each slot a `_` leaves
        // to the arguments `None`.
        let known: Option<Vec<Option<TyArg>>> = if param_args.is_empty() {
            constructed.and_then(|ty| {
                mojito_types::types::nominal_parts(ty)
                    .map(|(_, arguments)| arguments.iter().cloned().map(Some).collect())
            })
        } else {
            match self.resolve_partial_use_params(name, &info.params, param_args) {
                Ok((arguments, _)) => Some(arguments),
                // A run-time value spelled in the brackets is wrong whichever
                // constructor the arguments select.
                Err(TypeError::DynamicParameterValue) => {
                    return Err(TypeError::DynamicParameterValue);
                }
                Err(_) => None,
            }
        };
        let masked_known = |arguments: &[TyArg], known: &[Option<TyArg>]| -> Ty {
            TyKind::Struct(
                SymbolRef::new(name),
                arguments
                    .iter()
                    .zip(known)
                    .map(|(argument, known)| match known {
                        Some(_) => argument.clone(),
                        None => TyArg::Ty(Ty::none()),
                    })
                    .collect(),
            )
            .into()
        };
        // The element count a literal call binds `__literal_size__` to comes
        // first, then the instance the brackets or context spell, then the
        // arguments: an earlier pair's binding wins, and a later conflicting
        // one fails the agreement check below (the pin's
        // `identical(__literal_size__, length)`).
        let counted = literal_size
            .zip(
                sig.declared
                    .iter()
                    .find(|decl| decl.name() == mojito_types::types::ARRAY_LITERAL_SIZE_PARAM),
            )
            .map(|(count, size_decl)| {
                let own = std::slice::from_ref(size_decl);
                let mask: Vec<Option<TyArg>> = refinement
                    .iter()
                    .map(|argument| mentioned_binder(argument, own).map(|_| argument.clone()))
                    .collect();
                let count = TyArg::Val(mojito_types::param_expr::ParamExpr::of_value(
                    CtValue::Int(count as i64),
                ));
                let counted: Vec<TyArg> = mask
                    .iter()
                    .map(|slot| match slot {
                        Some(_) => count.clone(),
                        None => TyArg::Ty(Ty::none()),
                    })
                    .collect();
                (
                    masked_known(&refinement, &mask),
                    masked_known(&counted, &mask),
                )
            });
        let own_patterns: Vec<(Ty, Ty)> = counted
            .into_iter()
            .chain(known.iter().map(|known| {
                let spelled: Vec<TyArg> = known
                    .iter()
                    .map(|argument| argument.clone().unwrap_or_else(|| TyArg::Ty(Ty::none())))
                    .collect();
                (
                    masked_known(&refinement, known),
                    masked_known(&spelled, known),
                )
            }))
            .chain(bound.iter().map(|(pattern, actual)| {
                (
                    substitute_assoc(pattern, &defining(&refinement_view)),
                    actual.clone(),
                )
            }))
            .collect();
        // Which argument binders the spelled instance binds.
        let spelled_binders: Vec<bool> = known
            .iter()
            .flat_map(|known| {
                known
                    .iter()
                    .zip(&info.params)
                    .filter(|(_, decl)| decl.is_argument_binder(&info.params))
                    .map(|(argument, _)| argument.is_some())
            })
            .collect();
        // A default of the initializer's own never feeds the struct: a
        // refinement naming an own parameter no argument, no explicit own
        // argument, and no spelled instance determines leaves its struct
        // parameter uninferred.
        let spelled_own =
            bracket_bindings(&format!("{name}.__init__"), &sig.declared, explicit, None)?;
        for (index, ((decl, argument), defined)) in
            ParamDecl::aligned_pairs(decls, &refinement_view)
                .zip(&defined)
                .enumerate()
        {
            if !defined || spelled_binders.get(index).copied().unwrap_or_default() {
                continue;
            }
            let undetermined = sig.declared.iter().zip(&spelled_own).any(|(own, spelled)| {
                let own = std::slice::from_ref(own);
                spelled.is_empty()
                    && mentioned_binder(argument, own).is_some()
                    && !own_patterns.iter().any(|(pattern, _)| {
                        mentioned_binder(&TyArg::Ty(pattern.clone()), own).is_some()
                    })
            });
            if undetermined {
                return Err(TypeError::CannotInferTypeParam {
                    name: name.to_string(),
                    param: decl.name().to_string(),
                });
            }
        }
        let own = self.solve_constructor_own_params(
            name,
            sig,
            (explicit, &TySubst::new()),
            (&[], own_patterns.into_iter()),
        )?;
        let solved = own.apply(self, refined)?;
        let solved_refinement = mojito_types::types::nominal_parts(&solved)
            .map_or_default(|(_, arguments)| info.view_arguments(&arguments).into_owned());
        // The defined positions bind as the solved refinement spells them;
        // a free one is solved as an unrefined construction solves it.
        let masked = |arguments: &[TyArg]| -> Ty {
            TyKind::Struct(
                SymbolRef::new(name),
                arguments
                    .iter()
                    .zip(&defined)
                    .map(|(argument, defined)| {
                        if *defined {
                            argument.clone()
                        } else {
                            TyArg::Ty(Ty::none())
                        }
                    })
                    .collect(),
            )
            .into()
        };
        let (patterns, actuals): (Vec<Ty>, Vec<Ty>) =
            std::iter::once((masked(&binders), masked(&solved_refinement)))
                .chain(
                    bound
                        .iter()
                        .map(|(pattern, actual)| {
                            Ok::<_, TypeError>((
                                own.apply(
                                    self,
                                    &substitute_assoc(pattern, &defining(&solved_refinement)),
                                )?,
                                actual.clone(),
                            ))
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                )
                .unzip();
        let (patterns, actuals) =
            self.constructed_unification(name, constructed, &patterns, &actuals);
        let bound_parameters =
            self.resolve_use_params(name, &info.params, param_args, &patterns, &actuals)?;
        let spelled = canonical_arguments(name, &bound_parameters.arguments);
        for ((decl, (argument, expected)), defined) in decls
            .iter()
            .zip(
                spelled
                    .iter()
                    .zip(&canonical_arguments(name, &solved_refinement)),
            )
            .zip(&defined)
        {
            if *defined && argument != expected {
                return Err(TypeError::TypeMismatch {
                    expected: argument.to_string(),
                    found: expected.to_string(),
                    context: format!("parameter '{}' of the return type '{solved}'", decl.name()),
                });
            }
        }
        Ok((bound_parameters, own))
    }

    /// A pack element materializes like any other deduced instantiation
    /// argument (a literal binds `Int`, a string literal its declared
    /// `String`). A seam linking no `StringLiteral` declaration keeps the
    /// literal.
    pub(super) fn materialize_pack_element(&self, ty: &Ty) -> Ty {
        materialized_pack_element(&self.deduced_ty(ty))
    }

    /// The pack binders whose collector a call fills with a concatenation:
    /// several operands, at least one of them an unpacked pack, as upstream's
    /// `CallParamInf::inferForCall` binds such a pack. Each run of plain
    /// operands is one segment, the list of their materialized types, and
    /// each unpacked pack is the list it binds; the binder takes the spread
    /// of their `param_list.concat`.
    fn concatenated_packs(
        &self,
        patterns: &[Ty],
        actuals: &[Ty],
    ) -> Result<HashMap<mojito_types::param_expr::ParamId, Ty>, TypeError> {
        let mut grouped: Vec<(&mojito_types::param_expr::ParamId, Vec<&Ty>)> = Vec::new();
        for (pattern, actual) in patterns.iter().zip(actuals) {
            let TyKind::Param { binder, .. } = pattern.kind() else {
                continue;
            };
            if !binder.name.starts_with('*') {
                continue;
            }
            match grouped.iter_mut().find(|(id, _)| **id == binder.id) {
                Some((_, operands)) => operands.push(actual),
                None => grouped.push((&binder.id, vec![actual])),
            }
        }
        let mut concatenated = HashMap::new();
        for (id, operands) in grouped {
            let unpacked = |actual: &Ty| forwards_pack(actual) && !binds_pack_itself(actual, id);
            if operands.len() < 2 || !operands.iter().any(|actual| unpacked(actual)) {
                continue;
            }
            let mut segments = Vec::new();
            let mut run = Vec::new();
            for actual in operands {
                if !unpacked(actual) {
                    run.push(self.materialize_pack_element(actual));
                    continue;
                }
                if !run.is_empty() {
                    segments.push(self.param_context.type_list(std::mem::take(&mut run)));
                }
                segments.extend(self.pack_list_reference(actual));
            }
            if !run.is_empty() {
                segments.push(self.param_context.type_list(run));
            }
            let list = self
                .param_context
                .list_concat(&segments)
                .map_err(|error| TypeError::Unsupported(error.to_string()))?;
            concatenated.insert(
                id.clone(),
                TyKind::Dependent(mojito_types::types::DependentType::Parameter(list)).into(),
            );
        }
        Ok(concatenated)
    }

    /// The argument a type pack `id` takes from the runtime arguments its
    /// collector gathered: a caller's whole pack forwarded into it, or the
    /// tuple of the collected arguments' materialized types.
    fn collected_pack_argument(
        &self,
        id: &mojito_types::param_expr::ParamId,
        patterns: &[Ty],
        actuals: &[Ty],
    ) -> TyArg {
        let collected = patterns
            .iter()
            .zip(actuals)
            .filter(|(pattern, _)| matches!(pattern.kind(), TyKind::Param { binder, .. } if binder.id == *id));
        let mut elements = Vec::new();
        for (_, actual) in collected {
            if forwards_pack(actual) && !binds_pack_itself(actual, id) {
                return TyArg::Ty(actual.clone());
            }
            elements.push(self.materialize_pack_element(actual));
        }
        TyArg::type_list(elements)
    }
}

/// A constructor candidate's parameter types with the struct's origin binders
/// bound from the arguments, or the origin-binding failure that rejected the
/// candidate (`None` when the arguments simply did not match its slots).
type BoundConstructorParams = Result<(Vec<Ty>, ConstructorOriginBindings), Option<TypeError>>;

/// Whether a `*args: *Self.Ts` collector took exactly the elements of the
/// pack an application bound (`Bag[Int, String](1)` is short one). A
/// collector over an open pack, or a constructor without one, takes what it
/// is given.
fn collector_takes_bound_pack(
    sig: &MethodSig,
    pack_elements: Option<&(String, Vec<Ty>)>,
    overflow: usize,
) -> bool {
    let spreads_pack = sig.variadic.as_ref().is_some_and(|element| {
        mojito_types::types::pack_spread(std::slice::from_ref(element)).is_some()
    });
    match pack_elements {
        Some((_, elements)) if spreads_pack => overflow == elements.len(),
        _ => true,
    }
}

/// Whether an actual is a caller's whole pack, still a parameter, forwarded
/// into the callee's collector.
/// A generic constructor's own type arguments, as `subst` solved them in
/// declaration order; none unless every one is a solved type (a value
/// parameter of its own is left to the call's arguments).
/// Whether an initializer whose `out self` refines its result to `refined`
/// can construct `target`, an instance of the struct at its own binders
/// `instance`: every position the refinement defines is `target`'s, is an
/// origin slot `target` leaves unbound (`write_string(string: StringSpan)`
/// infers it from the refinement), or names one of the initializer's own
/// parameters (`own`), or one of its own origin binders (`own_origins`,
/// when its arguments can solve them), which a call solves and then checks.
pub(super) fn refinement_admits(
    refined: &Ty,
    instance: &Ty,
    own: &[ParamDecl],
    own_origins: &[mojito_types::origin::OriginParamId],
    target: &Ty,
) -> bool {
    let arguments =
        |ty| mojito_types::types::nominal_parts(ty).map(|(_, arguments)| arguments.into_owned());
    let (Some(refinement), Some(binders), Some(target)) =
        (arguments(refined), arguments(instance), arguments(target))
    else {
        return false;
    };
    refinement
        .iter()
        .zip(&binders)
        .zip(&target)
        .all(|((defined, binder), argument)| {
            defined == binder
                || defined == argument
                || matches!(
                    argument,
                    TyArg::Origin(mojito_types::origin::Origin::Unbound, ..)
                )
                || argument == binder
                || argument.is_unsolved()
                || mentioned_binder(defined, own).is_some()
                || matches!(defined, TyArg::Origin(origin, ..)
                    if names_own_origin_binder(origin, own_origins))
        })
}

/// Whether `origin` names one of the origin binders `own`.
fn names_own_origin_binder(
    origin: &mojito_types::origin::Origin,
    own: &[mojito_types::origin::OriginParamId],
) -> bool {
    use mojito_types::origin::Origin;
    match origin {
        Origin::Param(id) | Origin::Of(id) => own.contains(id),
        Origin::MutCast(inner, _) | Origin::Projected(inner, _) => {
            names_own_origin_binder(inner, own)
        }
        Origin::Union(members) => members
            .iter()
            .any(|member| names_own_origin_binder(member, own)),
        _ => false,
    }
}

/// The name of the first of `decls`' binders `argument` mentions, a type
/// binder anywhere in a type or a value binder in a compile-time expression.
fn mentioned_binder<'d>(argument: &TyArg, decls: &'d [ParamDecl]) -> Option<&'d str> {
    let binder = |id: &mojito_types::param_expr::ParamId| {
        decls
            .iter()
            .find(|decl| decl.id() == id)
            .map(ParamDecl::name)
    };
    let in_value = |value: &TyArg| match (value.as_type_value(), value.as_residual()) {
        (Some(ty), _) => mentioned_binder(&TyArg::Ty(ty.clone()), decls),
        (_, Some(expression)) => expression
            .free_parameters()
            .iter()
            .find_map(|reference| binder(&reference.id)),
        _ => None,
    };
    match argument {
        TyArg::Ty(ty) => {
            let found = std::cell::Cell::new(None);
            mojito_types::types::mentions(ty, &|nested| {
                let hit = match nested.kind() {
                    TyKind::Param {
                        binder: reference, ..
                    } => binder(&reference.id),
                    struct_ty if let Some((_, arguments)) = struct_ty.as_non_pointer_struct() => {
                        arguments.iter().find_map(|argument| match argument {
                            TyArg::Val(_) => in_value(argument),
                            _ => None,
                        })
                    }
                    _ => None,
                };
                if hit.is_some() {
                    found.set(hit);
                }
                hit.is_some()
            });
            found.get()
        }
        TyArg::Val(_) => in_value(argument),
        TyArg::Origin(..) => None,
    }
}

/// `subst` without the bindings of `sig`'s own compile-time parameters,
/// which [`Checker::solve_constructor_own_params`] solves apart.
fn struct_binders_only(subst: &TySubst, sig: &MethodSig) -> TySubst {
    subst
        .iter()
        .filter(|(id, _)| !sig.decls().iter().any(|decl| decl.id() == *id))
        .map(|(id, ty)| (id.clone(), ty.clone()))
        .collect()
}

fn forwards_pack(actual: &Ty) -> bool {
    mojito_types::types::pack_spread(std::slice::from_ref(actual)).is_some()
}

/// Whether the pack `bound` is the binder `id` itself, the self-binding a
/// collected element leaves behind rather than a forward of another pack.
fn binds_pack_itself(bound: &Ty, id: &mojito_types::param_expr::ParamId) -> bool {
    matches!(bound.kind(), TyKind::Param { binder, .. } if binder.id == *id)
}

/// A fieldwise construction's arguments in field order, keywords bound to the
/// fields they name.
fn fieldwise_arguments(
    name: &str,
    info: &StructInfo,
    args: &[Expr],
    kwargs: &[mojito_ast::ast::KwArg],
) -> Result<(Vec<Expr>, Vec<ArgSlot>), TypeError> {
    let field_names: Vec<String> = info.fields.iter().map(|(field, _)| field.clone()).collect();
    let keyword_names: Vec<&str> = kwargs.iter().map(|k| k.name.as_str()).collect();
    let slots = mojito_ast::call::match_fieldwise_slots(&field_names, args.len(), &keyword_names)
        .map_err(|error| error.into_type_error(name))?;
    let ordered = slots
        .iter()
        .filter_map(|slot| match slot {
            ArgSlot::Positional(position) => Some(args[*position].clone()),
            ArgSlot::Keyword(position) => Some(kwargs[*position].value.clone()),
            ArgSlot::Default => None,
        })
        .collect();
    Ok((ordered, slots))
}

/// The `TyKind::Param` of the earlier, non-variadic type binder `name` names in a
/// list being classified.
fn sibling_type_binder(decls: &[ParamDecl], name: &str) -> Option<Ty> {
    decls
        .iter()
        .find(|decl| {
            decl.name() == name
                && matches!(
                    decl,
                    ParamDecl::Type {
                        variadic: false,
                        ..
                    }
                )
        })
        .and_then(type_parameter)
}

/// The earlier trait-valued binder `name` names in a list being classified
/// (`Tr: type_of(Copyable)`), with its declared trait set.
fn sibling_trait_binder(decls: &[ParamDecl], name: &str) -> Option<(ParamRef, Vec<String>)> {
    decls.iter().find_map(|decl| match decl {
        ParamDecl::Value {
            ty,
            variadic: false,
            ..
        } if decl.name() == name
            && let TyKind::AnyTrait(bound) = ty.kind() =>
        {
            Some((decl.binder(), bound.clone()))
        }
        _ => None,
    })
}

/// Bind the pack `decl` of `decls` to the list `value`, its arguments:
/// its implicit list binder, already pushed to `tyargs` as a placeholder,
/// to the list, and the visible binder to its zero-sized `ParameterList` or
/// `TypeList`, as upstream binds both. `environment` reads a list of
/// values under either name.
fn bind_pack(
    decls: &[ParamDecl],
    decl: &ParamDecl,
    value: TyArg,
    tyargs: &mut Vec<TyArg>,
    environment: &mut HashMap<String, ParamExpr>,
) {
    let (Some(list), Some(pack_value)) = (ParamDecl::pack_list(decls, decl), decl.pack_value())
    else {
        if let Some(expr) = value.as_expr() {
            environment.insert(
                decl.name().trim_start_matches('*').to_string(),
                expr.clone(),
            );
        }
        tyargs.push(value);
        return;
    };
    if let Some(slot) = decls.iter().position(|other| other.id() == list.id())
        && let Some(placeholder) = tyargs.get_mut(slot)
    {
        *placeholder = value.clone();
    }
    if let Some(expr) = value.as_expr() {
        environment.insert(list.name().to_string(), expr.clone());
        environment.insert(
            decl.name().trim_start_matches('*').to_string(),
            expr.clone(),
        );
    }
    tyargs.push(TyArg::value(pack_value));
}

/// The type a pack's listed argument is: a type argument, or a type
/// value.
fn listed_type(argument: &TyArg) -> Option<&Ty> {
    match argument {
        TyArg::Ty(ty) => Some(ty),
        _ => argument.as_type_value(),
    }
}

/// Solve each value binder a default's type determines (`def g[t: T =
/// T[n=4]()]` over an infer-only `n`) into `solutions`.
fn solve_value_binders_from_defaults<'a>(
    decls: impl IntoIterator<Item = &'a ParamDecl>,
    solutions: &mut HashMap<String, ParamExpr>,
) {
    for decl in decls {
        if let ParamDecl::Value {
            default: Some(default),
            callable_default: None,
            ..
        } = decl
            && let (Some(declared), Some(actual)) =
                (decl.value_element_ty(), default.meta().as_value())
        {
            solve_value_args(declared, actual, solutions);
        }
    }
}

/// `decl` with each earlier value binder its value type names (`values:
/// KGENParamList[Tr]`, `mask: StaticTuple[Int, n]` after `n: Int`) replaced
/// by the argument `arguments` bound it, or `None` when it names none: a
/// slot's type reads the arguments bound before it.
fn with_earlier_arguments(
    decl: &ParamDecl,
    decls: &[ParamDecl],
    arguments: &[TyArg],
) -> Option<ParamDecl> {
    let ParamDecl::Value { ty, .. } = decl else {
        return None;
    };
    let context = mojito_types::param_expr::ParamContext::detached();
    let mut bindings = mojito_types::param_expr::ParamBindings::new();
    bindings.bind_value_arguments(&context, decls, arguments);
    let solved = mojito_types::types::replace_parameters(&context, ty, &bindings, 0).ok()?;
    (solved != **ty).then(|| decl.with_value_type(solved))
}

/// The argument the default `value` of the value parameter `name` of type
/// `ty` gives a use that omits it, under the earlier arguments
/// `environment`: the value it folds to, or a closed application it denotes
/// (`e: Extent = Extent(2, 3)`), which the elaborator evaluates.
fn default_argument(
    params: &mojito_types::param_expr::ParamContext,
    decls: &[ParamDecl],
    value: &ParamExpr,
    environment: &HashMap<String, ParamExpr>,
    ty: &Ty,
    name: &str,
) -> Result<TyArg, TypeError> {
    let context = || format!("default for parameter '{name}'");
    let value = match value.evaluate_named(environment) {
        Ok(value) => value,
        // A closed application the elaborator evaluates, or a default over
        // binders still open at the use (`Self.dtype` at a receiver in its
        // struct's own generic body), which each instance closes. The
        // earlier parameters it reads are their arguments (`w[dtype]()` at
        // `dtype = DType.float32`).
        Err(_) if value.meta().as_value() == Some(ty) => {
            let bindings = environment_bindings(params, decls, environment);
            return Ok(TyArg::expr(
                params
                    .replace(value, &bindings)
                    .unwrap_or_else(|_| value.clone()),
            ));
        }
        Err(_) => return Err(TypeError::NotComptime(context())),
    };
    let rendered = value.to_string();
    value
        .materialize_as(ty)
        .map(TyArg::value)
        .ok_or_else(|| TypeError::TypeMismatch {
            expected: ty.to_string(),
            found: rendered,
            context: context(),
        })
}

/// `decl` with the binders its value type names replaced by their solutions
/// in `subst`, or `None` when it names none.
fn substituted_value_decl(decl: &ParamDecl, subst: &TySubst) -> Option<ParamDecl> {
    let ParamDecl::Value { ty, .. } = decl else {
        return None;
    };
    let solved = mojito_types::types::substitute(ty, subst);
    (solved != **ty).then(|| decl.with_value_type(solved))
}

/// A constructor's own `decl` under its struct's solved binders: a value
/// binder's type, and a type binder's callable bound (`F: def() -> Self.T`).
fn substituted_own_decl(decl: &ParamDecl, struct_subst: &TySubst) -> ParamDecl {
    let mut solved = substituted_value_decl(decl, struct_subst).unwrap_or_else(|| decl.clone());
    if let ParamDecl::Type {
        callable_bound: Some(bound),
        ..
    } = &mut solved
    {
        *bound = mojito_types::types::substitute(bound, struct_subst);
    }
    solved
}

/// The value an omitted callable parameter with a default takes, for a
/// struct and a `def` alike, as upstream's call holds the default at the
/// call's binding of the earlier binders it reads: the function its default
/// names, `environment` and `subst` closing a specialization over earlier
/// binders (`twice[k]` is `twice[5]`, or `twice[j]` over a caller's open
/// `j`); the value the earlier callable parameter it repeats took (a symbol
/// or an enclosing binder's reference); or the arm a condition the call
/// decides selects, as the pin keys `S[f = seven]` by
/// `#kgen.func.symbol<@seven>`. A condition the call leaves open is
/// upstream's `POC::Cond` over its arms, an arm specializing over the
/// caller's binders `#kgen.bind_params` over its function's symbol, which
/// `generic` types. A repeat of a deferred slot, and a specialization over a
/// binder the use leaves unbound, stay deferred for the elaborator's
/// defaults.
fn omitted_callable_value(
    params: &mojito_types::param_expr::ParamContext,
    generic: &dyn Fn(&str) -> Option<Ty>,
    (decls, decl): (&[ParamDecl], &ParamDecl),
    bound: (&HashMap<String, ParamExpr>, &TySubst),
) -> TyArg {
    match decl {
        ParamDecl::Value {
            callable_default: Some(default),
            ty,
            ..
        } => callable_default_value(params, generic, decls, (default, ty), bound),
        _ => None,
    }
    .unwrap_or_else(|| TyArg::deferred(decl))
}

/// The bindings of each of `decls` `environment` holds an argument for,
/// under its spelling: its constant, or its residual expression over the
/// caller's binders.
fn environment_bindings(
    params: &mojito_types::param_expr::ParamContext,
    decls: &[ParamDecl],
    environment: &HashMap<String, ParamExpr>,
) -> mojito_types::param_expr::ParamBindings {
    let mut bindings = mojito_types::param_expr::ParamBindings::new();
    for decl in decls {
        if let Some(argument) = environment
            .get(decl.spelling())
            .filter(|argument| !argument.is_placeholder())
        {
            bindings.bind(decl.id().clone(), params.intern(argument));
        }
    }
    bindings
}

/// [`omitted_callable_value`]'s value of `default`, or `None` when the call
/// leaves it open.
fn callable_default_value(
    params: &mojito_types::param_expr::ParamContext,
    generic: &dyn Fn(&str) -> Option<Ty>,
    decls: &[ParamDecl],
    (default, ty): (&CallableDefault, &Ty),
    (environment, subst): (&HashMap<String, ParamExpr>, &TySubst),
) -> Option<TyArg> {
    match default {
        CallableDefault::Symbol(symbol) => {
            let value = TyArg::value(CtValue::FuncSymbol(symbol.clone()));
            let mut bindings = environment_bindings(params, decls, environment);
            for (id, ty) in subst {
                bindings.bind_type(id.clone(), ty.clone());
            }
            binds_every_read(decls, &value, (environment, subst))
                .then(|| {
                    mojito_types::types::replace_argument_parameters(params, &value, &bindings)
                })
                .and_then(Result::ok)
        }
        CallableDefault::Parameter(earlier) => environment
            .get(&*earlier.name)
            .filter(|value| {
                matches!(value.as_constant(), Some(CtValue::FuncSymbol(_)))
                    || value.as_decl_ref().is_some()
            })
            .cloned()
            .map(TyArg::expr),
        CallableDefault::If {
            condition,
            then_value,
            else_value,
        } => {
            let arm = |arm: &CallableDefault| {
                callable_default_value(params, generic, decls, (arm, ty), (environment, subst))
            };
            match condition.evaluate_named(environment) {
                Ok(CtValue::Bool(true)) => arm(then_value),
                Ok(CtValue::Bool(false)) => arm(else_value),
                // A condition over the caller's open binders selects
                // lazily, upstream's `POC::Cond` over the two arms.
                _ => {
                    let read = TyArg::expr(condition.clone());
                    if !binds_every_read(decls, &read, (environment, subst)) {
                        return None;
                    }
                    let bindings = environment_bindings(params, decls, environment);
                    let operand = |value: TyArg| match (value.as_residual(), value.as_value()) {
                        (Some(expr), _) => Some(expr.clone()),
                        (_, Some(closed @ CtValue::FuncSymbol(symbol)))
                            if mojito_types::types::ct_value_is_symbolic(closed) =>
                        {
                            open_specialization(params, generic, symbol)
                        }
                        (_, Some(closed)) => params.constant_as(closed.clone(), ty).ok(),
                        _ => None,
                    };
                    let operands = [
                        params.replace(condition, &bindings).ok()?,
                        operand(arm(then_value)?)?,
                        operand(arm(else_value)?)?,
                    ];
                    params
                        .op(mojito_types::param_expr::ParamOp::Cond, &operands)
                        .ok()
                        .map(TyArg::expr)
                }
            }
        }
    }
}

/// The specialization `symbol` over the caller's open binders (`twice[j]`)
/// as a parameter expression: upstream's `#kgen.bind_params` over the
/// function's symbol, typed by its generic signature `generic` gives, which
/// folds to the closed `#kgen.func.symbol` once an instance binds them.
fn open_specialization(
    params: &mojito_types::param_expr::ParamContext,
    generic: &dyn Fn(&str) -> Option<Ty>,
    symbol: &FuncSymbolRef,
) -> Option<ParamExpr> {
    let ty = generic(&symbol.symbol)?;
    let decls = &ty.as_generic_func()?.decls;
    if decls.len() != symbol.arguments.len() {
        return None;
    }
    let args = decls
        .iter()
        .zip(&symbol.arguments)
        .map(|(decl, argument)| params.argument_expr(decl, argument).ok().map(Some))
        .collect::<Option<Vec<_>>>()?;
    let generator = params
        .constant_typed(
            CtValue::FuncSymbol(FuncSymbolRef::bare(symbol.symbol.as_str())),
            mojito_types::param_expr::MetaTy::value(ty.clone()),
        )
        .ok()?;
    params.bind_params(&generator, &args).ok()
}

/// Whether the call binds each of `decls` that `value` reads: a type binder
/// in `subst`, a value binder in `environment`, as a constant or a residual
/// over the caller's binders.
fn binds_every_read(
    decls: &[ParamDecl],
    value: &TyArg,
    (environment, subst): (&HashMap<String, ParamExpr>, &TySubst),
) -> bool {
    let bound = |earlier: &ParamDecl| match earlier {
        ParamDecl::Type { id, .. } => subst.contains_key(id),
        _ => environment
            .get(earlier.spelling())
            .is_some_and(|argument| !argument.is_placeholder()),
    };
    decls
        .iter()
        .all(|earlier| bound(earlier) || !value.names_binder(&earlier.binder()))
}

impl Checker {
    /// The explicit-bracket binding [`Self::resolve_use_params`] and
    /// [`Self::resolve_partial_use_params`] share, over `declared`, the
    /// use's whole declared list, as upstream's binder binds it: an origin
    /// argument binds its origin binder's declared slot and comes back in
    /// [`BoundParameters::origins`], the argument view's binders
    /// ([`ParamDecl::argument_binders`]) solve to the bound arguments, and
    /// every attribute is keyed by its declared slot. `unbound`, when
    /// given, names the arguments that bind and the slots the list leaves
    /// open, each read as its own binder, or, with its flag set, solved
    /// from `patterns` against `actuals` as a construction's are.
    #[allow(clippy::too_many_lines, reason = "TODO: split this pass")]
    fn bind_bracket_params(
        &self,
        name: &str,
        declared: &[ParamDecl],
        (param_args, explicit): (&[mojito_ast::ast::ParamArg], &ExplicitTypes),
        unbound: Option<(&mojito_ast::call::UnboundSlots, bool)>,
        patterns: &[Ty],
        actuals: &[Ty],
    ) -> Result<BoundParameters, TypeError> {
        // The binders the bracket names are bound before any argument is
        // consulted, as upstream binds a call's explicit parameters first:
        // an argument then only solves the binders they leave open, and
        // converts to the bound type (`Two[List[Int]]([3, 4], [5])`).
        let mut subst: TySubst = explicit.subst.clone();
        let (unbound, solve_open) =
            unbound.map_or((None, false), |(slots, solve)| (Some(slots), solve));
        let mut bound = bracket_bindings(name, declared, param_args, unbound)?;
        let BracketOrigins {
            origins,
            mutabilities,
        } = self.bound_bracket_origins(name, declared, &bound, (explicit, BracketUse::Call))?;
        let mut attributes = DeclaredAttributes::new(declared);
        for origin in &origins {
            attributes.bind(origin.slot, origin.position, origin.attribute.clone());
        }
        for mutability in mutabilities {
            attributes.bind(mutability.slot, mutability.position, Some(mutability.value));
        }
        // The argument view's binders solve; `slots` maps each to its
        // declared slot.
        let slots: Vec<usize> = (0..declared.len())
            .filter(|&index| declared[index].is_argument_binder(declared))
            .collect();
        let view = ParamDecl::argument_view(declared);
        let decls = &*view;
        let bound: Vec<_> = slots
            .iter()
            .map(|&slot| std::mem::take(&mut bound[slot]))
            .collect();
        let open = |index: usize| unbound.is_some_and(|open| open.open[slots[index]].is_some());
        // Infer parameters hidden before `//` even when later parameters
        // were supplied explicitly (`hash[Fnv1a](value)` infers `T` from
        // `value` while binding the explicit hasher argument). A pack
        // pattern (`*args: *Self.Ts`) is bound from the arguments above,
        // each element checked against its bound there; unifying it
        // would tie the pack to the first collected argument.
        for (pattern, actual) in patterns.iter().zip(actuals) {
            if matches!(pattern.kind(), TyKind::Param { binder, .. } if binder.name.starts_with('*'))
            {
                continue;
            }
            // A pattern the bracket closes solves nothing: its type is the
            // caller's (`Pair[Self.B, Self.A](...)` inside `Pair`, whose
            // binders share the callee's), checked as the argument converts.
            let pattern = substitute(pattern, &explicit.subst);
            if !explicit.subst.is_empty()
                && !decls.iter().any(|decl| {
                    !explicit.subst.contains_key(decl.id())
                        && mojito_types::types::names_binder(&pattern, &decl.binder())
                })
            {
                continue;
            }
            unify(&pattern, actual, &mut subst, &|ty: &Ty| self.deduced_ty(ty))?;
        }
        // A value binder no bracket argument spells is solved from the
        // argument types as in an inferred call (`bitcast[DType.uint8,
        // 4](x)` solves `src_dtype` and `src_width` from `x`).
        let mut value_solutions = HashMap::new();
        for (pattern, actual) in patterns.iter().zip(actuals) {
            solve_value_args(pattern, actual, &mut value_solutions);
        }
        self.solve_value_binders_from_brackets(decls, &bound, &mut value_solutions);
        solve_value_binders_from_defaults(
            decls
                .iter()
                .zip(&bound)
                .enumerate()
                .filter(|(index, (_, arguments))| arguments.is_empty() && !open(*index))
                .map(|(_, (decl, _))| decl),
            &mut value_solutions,
        );
        // A callable binder the bracket binds (`_MapIterator[Function]`)
        // solves the binders its contract names from the bound type's own
        // contract, as one an argument binds does.
        for (index, (decl, arguments)) in decls.iter().zip(&bound).enumerate() {
            if let (
                ParamDecl::Type {
                    id,
                    callable_bound: Some(_),
                    variadic: false,
                    ..
                },
                [(position, _)],
            ) = (decl, arguments.as_slice())
                && let Some(TyArg::Ty(ty)) = explicit
                    .resolved(slots[index], *position)
                    .map(|resolved| resolved.value)
            {
                subst.entry(id.clone()).or_insert(ty);
            }
        }
        unify_through_callable_bounds(self, decls, &mut subst)?;
        self.solve_binders_from_values(decls, &mut subst, |index, declared| {
            self.bound_value_ty(&bound[index], declared)
        })?;
        let mut trait_solutions = self.solve_trait_binders_from_lists(
            decls,
            |index| bound[index].is_empty() && !open(index),
            |index, declared| self.bound_value_ty(&bound[index], declared),
        )?;
        self.solve_trait_binders_from_generators(
            decls,
            &bound,
            |index| bound[index].is_empty() && !open(index),
            &mut trait_solutions,
        );
        let mut tyargs = Vec::with_capacity(decls.len());
        let mut value_environment = HashMap::new();
        for (index, (decl, arguments)) in decls.iter().zip(bound).enumerate() {
            let typed = substituted_value_decl(decl, &subst);
            let typed =
                with_earlier_arguments(typed.as_ref().unwrap_or(decl), decls, &tyargs).or(typed);
            let decl = typed.as_ref().unwrap_or(decl);
            // An unbound slot reads its own binder, as a generic body's
            // identity arguments do, so later slots' types see it open; a
            // construction's is solved from its arguments below.
            if open(index) && !solve_open {
                tyargs.push(decl.own_argument());
                continue;
            }
            // A value pack's list binder is solved from the pack's own
            // arguments, which come after it: upstream infers the
            // `vs.values` binder from the visible `vs`'s.
            if decl.is_pack_list() {
                tyargs.push(TyArg::value(CtValue::Tuple(Vec::new())));
                continue;
            }
            let variadic = matches!(
                decl,
                ParamDecl::Type { variadic: true, .. } | ParamDecl::Value { variadic: true, .. }
            );
            if variadic {
                // A pack no bracket argument binds is inferred from the
                // runtime arguments, as Mojo binds `scaled[3](7, "x")`'s
                // `*Us` beside the explicit `n`.
                // A type pack's types are its list binder's.
                let type_list = ParamDecl::pack_list(decls, decl)
                    .filter(|_| decl.is_type_pack())
                    .or_else(|| matches!(decl, ParamDecl::Type { .. }).then_some(decl));
                if arguments.is_empty()
                    && let Some(ParamDecl::Type { id, .. }) = type_list
                {
                    let argument = self.collected_pack_argument(id, patterns, actuals);
                    if let TyArg::Ty(pack) = &argument {
                        subst.insert(id.clone(), pack.clone());
                    }
                    bind_pack(
                        decls,
                        &decls[index],
                        argument,
                        &mut tyargs,
                        &mut value_environment,
                    );
                    continue;
                }
                // A spread of a value pack that is still a parameter
                // (`PL[*vs]`, `PL[*Self.vs]`) forwards that pack whole,
                // and a spread `ParameterList` construction its raw list
                // (`It[*ParameterList[Self.values]()]`).
                if let [(position, argument)] = arguments.as_slice()
                    && type_list.is_none()
                    && let Some(list) = self
                        .value_pack_spread(argument)
                        .map(|pack| Ok(TyArg::expr(pack)))
                        .or_else(|| {
                            self.parameter_list_spread(argument)
                                .map(|spread| spread.map(|(_, raw)| raw))
                        })
                {
                    let value = list?;
                    // The spread construction is compile-time only: the
                    // list it binds is its attribute.
                    attributes.bind(
                        slots[index],
                        *position,
                        match argument {
                            mojito_ast::ast::ParamArg::Value(_) => Some(value.clone()),
                            mojito_ast::ast::ParamArg::Named { .. } => {
                                bracket_attribute(argument, &value)
                            }
                        },
                    );
                    bind_pack(
                        decls,
                        &decls[index],
                        value,
                        &mut tyargs,
                        &mut value_environment,
                    );
                    continue;
                }
                // Each argument binds one value of the pack's element,
                // as upstream checks a variadic argument against its
                // list's `getParameterListInfo().elementType`, and one
                // type of a type pack's list.
                let element = decl
                    .value_element_ty()
                    .map(|element| decl.with_value_type(element.clone()))
                    .or_else(|| {
                        type_list
                            .filter(|list| list.id() != decl.id())
                            .map(|list| list.named(decl.name()))
                    });
                let element = element.as_ref().unwrap_or(decl);
                let mut values = Vec::with_capacity(arguments.len());
                for (position, argument) in arguments {
                    // A spread of a computed list binds its elements,
                    // or the list itself while a length in it is open.
                    if let Some(operand) = argument.spread_operand()
                        && operand.spread_pack_name().is_none()
                    {
                        values.extend(self.spread_pack_values(operand)?);
                        continue;
                    }
                    let resolved = self.resolve_param_arg(element, argument)?;
                    attributes.bind(slots[index], position, resolved.bracket_attribute(argument));
                    if matches!(resolved.value, TyArg::Origin(..)) {
                        return Err(TypeError::Unsupported(
                            "an origin argument cannot bind a type or value parameter".to_string(),
                        ));
                    }
                    values.push(resolved.value);
                }
                // A spread of a pack that is still a parameter forwards
                // that pack whole, as `Self`'s own argument spells it.
                let spread: Vec<Ty> = values.iter().filter_map(listed_type).cloned().collect();
                Self::reject_mixed_spread(name, &spread)?;
                if let [single] = values.as_slice()
                    && let Some(pack) = listed_type(single)
                    && (mojito_types::types::pack_spread(std::slice::from_ref(pack)).is_some()
                        || mojito_types::types::list_spread(pack).is_some())
                {
                    if let Some(ParamDecl::Type { id, .. }) = type_list {
                        subst.insert(id.clone(), (*pack).clone());
                    }
                    bind_pack(
                        decls,
                        &decls[index],
                        TyArg::Ty((*pack).clone()),
                        &mut tyargs,
                        &mut value_environment,
                    );
                    continue;
                }
                let list = TyArg::value_list(values).ok_or_else(|| {
                    TypeError::InvariantViolation("a pack lists an origin".to_string())
                })?;
                bind_pack(
                    decls,
                    &decls[index],
                    list,
                    &mut tyargs,
                    &mut value_environment,
                );
                continue;
            }
            let tyarg = if let Some((position, argument)) = arguments.first() {
                let resolved = explicit
                    .resolved(slots[index], *position)
                    .map_or_else(|| self.resolve_param_arg(decl, argument), Ok)?;
                attributes.bind(
                    slots[index],
                    *position,
                    resolved.bracket_attribute(argument),
                );
                resolved.value
            } else if let Some(solved) = trait_solutions.get(decl.id()) {
                TyArg::expr(solved.clone())
            } else if let ParamDecl::Value { name: pname, .. } = decl
                && let Some(solved) = value_solutions.get(pname)
            {
                TyArg::expr(solved.clone())
            } else if open(index)
                && let ParamDecl::Value { .. } = decl
            {
                return Err(self.unsolved_binder(name, decl, patterns, actuals));
            } else if let ParamDecl::Value {
                callable_default: Some(_),
                ..
            } = decl
            {
                omitted_callable_value(
                    &self.param_context,
                    &|symbol| self.generic_function_ty(symbol),
                    (decls, decl),
                    (&value_environment, &subst),
                )
            } else if let ParamDecl::Value {
                default: Some(value),
                ty,
                ..
            } = decl
            {
                default_argument(
                    &self.param_context,
                    decls,
                    value,
                    &value_environment,
                    ty,
                    decl.name(),
                )?
            } else if let ParamDecl::Type {
                id,
                name: pname,
                bounds,
                ..
            } = decl
                && let Some(inferred) = subst.get(id)
            {
                // An inferred binder meets its bounds as in an inferred
                // call ([`Self::resolve_use_params`]).
                if let Some(bound) = bounds
                    .iter()
                    .find(|bound| !self.conforms_to(inferred, bound))
                {
                    return Err(TypeError::TraitNotSatisfied {
                        param: pname.clone(),
                        ty: inferred.to_string(),
                        trait_name: bound.clone(),
                        reason: self.trait_failure_reason(inferred, bound),
                    });
                }
                TyArg::Ty(inferred.clone())
            } else if !open(index)
                && let ParamDecl::Type {
                    default: Some(ty), ..
                } = decl
            {
                TyArg::Ty((*ty).clone())
            } else {
                return Err(self.unsolved_binder(name, decl, patterns, actuals));
            };
            if let (ParamDecl::Type { id, .. }, TyArg::Ty(t)) = (decl, &tyarg) {
                subst.insert(id.clone(), t.clone());
            }
            if let Some(value) = tyarg.as_expr() {
                value_environment.insert(
                    decl.name().trim_start_matches('*').to_string(),
                    value.clone(),
                );
            }
            tyargs.push(tyarg);
        }
        // A `_` the arguments solved is the attribute of what it binds.
        if solve_open && let Some(unbound) = unbound {
            let listed = &param_args[..unbound.listed];
            let keywords = mojito_ast::call::bracket_keywords(listed);
            let matched = mojito_ast::call::match_parameter_slots(declared, &keywords)
                .map_err(|error| error.into_type_error(name))?;
            for (position, slot) in matched.into_iter().enumerate() {
                if !unbound.kept.contains(&position) {
                    let solved = ParamDecl::argument_position(declared, slot)
                        .and_then(|index| tyargs.get(index))
                        .cloned();
                    attributes.bind(slot, position, solved);
                }
            }
        }
        // A partial binding's bounds and `where` clauses wait for the
        // generator's application, which binds every slot.
        if solve_open || !unbound.is_some_and(mojito_ast::call::UnboundSlots::any_open) {
            self.validate_callable_parameter_bounds(name, decls, &tyargs)?;
            self.validate_trait_parameter_bounds(name, decls, &tyargs)?;
            self.validate_generic_constraints(name, decls, &tyargs)?;
        }
        Ok(BoundParameters {
            subst,
            arguments: tyargs,
            attributes,
            origins,
        })
    }
}

/// Each of `decls`' bracket arguments in `param_args`, with its source
/// position, bound as [`mojito_ast::call::match_parameter_slots`] binds them:
/// positional arguments to the slots that are not infer-only, in order, then
/// keyword ones by name, an infer-only binder included.
fn bracket_bindings<'a>(
    name: &str,
    decls: &[ParamDecl],
    param_args: &'a [mojito_ast::ast::ParamArg],
    unbound: Option<&mojito_ast::call::UnboundSlots>,
) -> Result<Vec<Vec<(usize, &'a mojito_ast::ast::ParamArg)>>, TypeError> {
    let listed = &param_args[..unbound.map_or(param_args.len(), |slots| slots.listed)];
    let keywords = mojito_ast::call::bracket_keywords(listed);
    let slots = mojito_ast::call::match_parameter_slots(decls, &keywords)
        .map_err(|error| error.into_type_error(name))?;
    let mut bound: Vec<Vec<(usize, &mojito_ast::ast::ParamArg)>> = vec![Vec::new(); decls.len()];
    for (position, (argument, index)) in listed.iter().zip(slots).enumerate() {
        if unbound.is_some_and(|slots| !slots.kept.contains(&position)) {
            continue;
        }
        let argument = match argument {
            mojito_ast::ast::ParamArg::Named { value, .. } => &**value,
            positional @ mojito_ast::ast::ParamArg::Value(_) => positional,
        };
        bound[index].push((position, argument));
    }
    Ok(bound)
}

/// One generic constructor overload the arguments match: its rank, its
/// solved struct parameters, and the solved parameter type each bound
/// argument is checked against once it wins.
/// An `__init__`'s own compile-time parameters, solved from a
/// construction's arguments.
#[derive(Default)]
struct OwnParameters {
    subst: TySubst,
    values: DependentValues,
    /// The solution over the own list's argument view.
    arguments: Vec<TyArg>,
    /// The solution over the own whole declared list, origin binders and
    /// their `mut=` binders in place ([`Checker::declared_call_arguments`]).
    declared: Vec<TyArg>,
    /// The own origin binders the explicit `T.__init__[ks]` list bound.
    bracket: HashMap<mojito_types::origin::OriginParamId, mojito_types::origin::Origin>,
    /// The own origin binders the arguments' places bound.
    origins: Option<ConstructorOriginBindings>,
    /// The own `mut=` binders the construction leaves open
    /// ([`Checker::call_values`]).
    open: Vec<mojito_types::param_expr::ParamId>,
}

impl OwnParameters {
    /// `ty`, a parameter type over the struct's arguments, at these own
    /// parameters too, the bracket's origins first.
    fn apply(&self, checker: &Checker, ty: &Ty) -> Result<Ty, TypeError> {
        let binder_mutability =
            |_, origin: &mojito_types::origin::Origin| checker.bound_origin_mutability(origin);
        let ty = &super::generics::bind_struct_origins(ty, &self.bracket, &binder_mutability);
        let ty = &self
            .origins
            .as_ref()
            .map_or_else(|| ty.clone(), |origins| origins.substitute(ty));
        if self.arguments.is_empty() && self.values.is_empty() && self.open.is_empty() {
            return Ok(ty.clone());
        }
        let substituted = checker.resolve_assoc_ty(&substitute(ty, &self.subst));
        checker
            .resolve_dependent_ty(&substituted, &self.values)
            .map(|resolved| checker.defer_mutability_reads(&resolved, &self.open))
    }
}

struct GenericConstructorMatch {
    rank: usize,
    /// How many arguments with a lane the candidate binds to a bare type
    /// parameter (`CallableOverloadMatch::simd_erasures`).
    simd_erasures: usize,
    sig: MethodSig,
    tyargs: Vec<TyArg>,
    /// The selected `__init__`'s own compile-time parameters.
    own_arguments: Vec<TyArg>,
    /// [`Self::own_arguments`] over the own whole declared list
    /// ([`OwnParameters::declared`]).
    own_declared: Vec<TyArg>,
    /// The error the selected `__init__` raises, at the struct's and its
    /// own solved parameters.
    error: Option<Ty>,
    /// Indexed by position in the scored bound (regular slots, then
    /// variadic overflow), the forwarded pack left out.
    expected: Vec<(usize, Ty)>,
    slots: Vec<ArgSlot>,
    overflow: Vec<usize>,
    subst: TySubst,
    pointer_origins: ConstructorOriginBindings,
}

/// How a selected `__init__` binds a construction's arguments, as
/// [`Checker::record_constructor_call`] records them.
struct ConstructorBinding<'a> {
    slots: &'a [ArgSlot],
    conventions: &'a [Option<ArgConvention>],
    ref_params: &'a [Option<mojito_types::origin::RefSig>],
    /// The positions the `*args` collector gathers.
    collected: Gathered<'a>,
    raises: bool,
    error: Option<&'a Ty>,
    exclusivity: ConstructorExclusivity<'a>,
}

impl<'a> ConstructorBinding<'a> {
    /// `overflow` holds the positions the signature's `*args` collector
    /// gathers.
    fn of_signature(
        sig: &'a MethodSig,
        slots: &'a [ArgSlot],
        overflow: &'a [usize],
        exclusivity: ConstructorExclusivity<'a>,
    ) -> Self {
        let collected = Gathered::of_convention(sig.variadic_convention, overflow);
        Self {
            slots,
            conventions: &sig.conventions,
            ref_params: &sig.ref_params,
            collected,
            raises: sig.raises,
            error: sig.error.as_ref(),
            exclusivity,
        }
    }

    /// The synthesized fieldwise `__init__`'s binding of the field-ordered
    /// arguments, by the conventions the check gives its parameters
    /// ([`Checker::fieldwise_conventions`]): no parameter is `ref`, it
    /// gathers nothing, and it never raises.
    const fn fieldwise(
        slots: &'a [ArgSlot],
        conventions: &'a [Option<ArgConvention>],
        exclusivity: ConstructorExclusivity<'a>,
    ) -> Self {
        Self {
            slots,
            conventions,
            ref_params: &[],
            collected: Gathered::NONE,
            raises: false,
            error: None,
            exclusivity,
        }
    }
}

/// The initializer a construction selected, beyond how it binds the
/// arguments ([`ConstructorBinding`]): the instance it constructs, and its
/// own compile-time arguments over its own declared list.
#[derive(Clone, Copy)]
struct ConstructedInstance<'a> {
    instance: &'a Ty,
    own: &'a [ParamDecl],
    own_declared: &'a [TyArg],
    /// The slots of the call's own arguments, when the binding's slots
    /// index arguments the check reordered (a fieldwise construction's
    /// keywords, put in field order).
    call_slots: Option<&'a [ArgSlot]>,
}

/// What a construction's within-call exclusivity is judged against, as
/// [`ExclusivityCallee`] spells it for the selected `__init__`.
struct ConstructorExclusivity<'a> {
    /// The constructed type, which names the initializer call.
    callee: String,
    parameter_names: &'a [String],
    declared: Vec<Ty>,
    /// The parameter type each slot binds, aligned with the slots.
    bound: Vec<Ty>,
    nested_origins: NestedOrigins,
    gathered: CollectedArguments<'a>,
}

/// Bind each origin slot `bracket` leaves open to the one `instance`
/// binds, as a spelled bracket's origin argument does: the construction of
/// an instance with no source spelling (the initializer list `{...}` at
/// `Span[T, o]`) is `Span[T, o](...)`, never a construction whose arguments
/// pick the origin. A slot the instance binds to the receiver's symbolic
/// origin (`origin_of(self)` in a signature) is the receiver argument's to
/// bind, as it names no place of its own.
fn bind_instance_origins(
    bracket: &mut super::type_resolution::StructBracket,
    info: &StructInfo,
    instance: &Ty,
) {
    use mojito_types::origin::Origin;
    let Some((_, arguments)) = nominal_parts(instance) else {
        return;
    };
    let origins = arguments.iter().filter_map(|argument| match argument {
        TyArg::Origin(origin, ..) => Some(origin),
        _ => None,
    });
    for (tail, ((id, _), origin)) in info.origin_decls().zip(origins).enumerate() {
        if matches!(origin, Origin::Unbound | Origin::SelfParam)
            || bracket.bound.iter().any(|explicit| explicit.id == id)
        {
            continue;
        }
        let slot = info
            .params
            .iter()
            .position(|decl| matches!(decl, ParamDecl::Origin { origin, .. } if *origin == id))
            .unwrap_or_default();
        // The instance binds the slot with no bracket argument, so no
        // source position and no attribute.
        bracket.bound.push(BoundOrigin {
            slot,
            id,
            position: 0,
            attribute: None,
            origin: origin.clone(),
            mutability: None,
        });
        if let Some(entry) = bracket.origins.get_mut(tail) {
            *entry = origin.clone();
        }
    }
}

/// The substitution a construction of `name` types its arguments under:
/// the bracket's `explicit` bindings, extended by each type argument the
/// `constructed` instance binds that the bracket leaves open. Upstream's
/// callee of a construction at a contextual type is that type's
/// `__init__`, every struct parameter bound before an argument is checked,
/// so a display argument at a `Self.T` slot is built at the bound type
/// (`{[1, 2], [3]}` at `Set[List[Int]]`). The type counterpart of
/// [`bind_instance_origins`]; an argument still holding `_` is the solve's.
fn instance_argument_subst(
    info: &StructInfo,
    name: &str,
    constructed: Option<&Ty>,
    explicit: &TySubst,
) -> TySubst {
    let mut subst = explicit.clone();
    let instance = constructed
        .and_then(nominal_parts)
        .filter(|(owner, _)| *owner == name);
    if let Some((_, arguments)) = instance {
        for (id, ty) in mojito_types::types::struct_argument_substitution(&info.params, &arguments)
        {
            if !mojito_types::types::contains_infer(&ty) {
                subst.entry(id).or_insert(ty);
            }
        }
    }
    subst
}

/// `arguments` as the instance of `name` they spell holds them: a bridged
/// struct's (`SIMD`'s) arguments fold as its `Ty` does, so a bracket's
/// `SIMDLength(1)` application and a refinement's folded `1` agree.
fn canonical_arguments(name: &str, arguments: &[TyArg]) -> Vec<TyArg> {
    let instance: Ty = TyKind::Struct(SymbolRef::new(name), arguments.to_vec()).into();
    mojito_types::types::nominal_parts(&instance).map_or_else(
        || arguments.to_vec(),
        |(_, arguments)| arguments.into_owned(),
    )
}

/// The error of infer-only parameter `tp` whose type reads a parameter of
/// `later`, the rest of its list, that the caller binds explicitly: upstream
/// infers every infer-only parameter ahead of the explicit ones, so its
/// type cannot depend on one (`$_mlir_origin_o: _LitOriginTypeOfMut[m]`
/// of `def f[m: Bool, o: Origin[mut=m]]`).
fn inferred_dependency_error(
    tp: &mojito_ast::ast::TypeParam,
    later: &[mojito_ast::ast::TypeParam],
) -> Option<TypeError> {
    if !tp.infer_only {
        return None;
    }
    let annotation = tp.value_type.as_ref()?;
    let reads = type_param_reads(tp);
    let param = later
        .iter()
        .filter(|sibling| !sibling.infer_only)
        .find(|sibling| reads.contains(&sibling.name))?;
    Some(TypeError::InferredDependsOnExplicit {
        ty: inferred_type_spelling(annotation),
        param: param.name.clone(),
    })
}

/// The names `tp`'s value-type annotation reads.
fn type_param_reads(tp: &mojito_ast::ast::TypeParam) -> Vec<String> {
    tp.value_type.as_ref().map_or_default(expr_reads)
}

/// The names `expr` reads.
fn expr_reads(expr: &Expr) -> Vec<String> {
    struct Reads(Vec<String>);
    impl mojito_ast::visit::Visitor for Reads {
        fn visit_expr(&mut self, expr: &Expr) {
            if let ExprKind::Identifier(name) = &expr.kind {
                self.0.push(name.clone());
            }
        }
    }
    let mut reads = Reads(Vec::new());
    mojito_ast::visit::walk_expr(&mut reads, expr);
    reads.0
}

/// `tp` with each bracket argument of its value-type application that
/// reads one of `binders` dropped: `o: Origin[mut=m]` of `o: Origin[mut=m,
/// _mlir_origin=$_mlir_origin_o]`, as spelled before upstream synthesizes
/// the implicit binder.
fn without_binder_arguments(
    tp: &mojito_ast::ast::TypeParam,
    binders: &[&str],
) -> mojito_ast::ast::TypeParam {
    fn reads_binder(argument: &mojito_ast::ast::ParamArg, binders: &[&str]) -> bool {
        match argument {
            mojito_ast::ast::ParamArg::Value(value) => expr_reads(value)
                .iter()
                .any(|name| binders.contains(&name.as_str())),
            mojito_ast::ast::ParamArg::Named { value, .. } => reads_binder(value, binders),
        }
    }
    let mut tp = tp.clone();
    let stripped = tp.value_type.as_ref().and_then(|annotation| {
        let (name, args) = annotation.bracket_application()?;
        let kept: Vec<_> = args
            .iter()
            .filter(|argument| !reads_binder(argument, binders))
            .cloned()
            .collect();
        if kept.len() == args.len() {
            return None;
        }
        if kept.is_empty() {
            return Some(Expr::new(
                ExprKind::Identifier(name.to_string()),
                annotation.span,
            ));
        }
        mojito_ast::ast::named_subscript(name, &kept, annotation.span)
    });
    if let Some(stripped) = stripped {
        tp.value_type = Some(stripped);
    }
    tp
}

/// An infer-only parameter's annotation as upstream prints its type in
/// [`TypeError::InferredDependsOnExplicit`]: the raw origin type
/// `_LitOriginTypeOfMut[m]` as `LITOrigin[m]`, any other application
/// or name as spelled.
fn inferred_type_spelling(annotation: &Expr) -> String {
    let operand = |argument: &mojito_ast::ast::ParamArg| match argument {
        mojito_ast::ast::ParamArg::Value(Expr {
            kind: ExprKind::Identifier(name),
            ..
        }) => name.clone(),
        _ => "...".to_string(),
    };
    match &annotation.kind {
        ExprKind::Identifier(name) => name.clone(),
        _ => annotation.bracket_application().map_or_else(
            || "...".to_string(),
            |(name, args)| {
                let name = if name.rsplit('$').next() == Some("_LitOriginTypeOfMut") {
                    "LITOrigin"
                } else {
                    name
                };
                let args: Vec<String> = args.iter().map(operand).collect();
                format!("{name}[{}]", args.join(", "))
            },
        ),
    }
}
