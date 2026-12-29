//! `@always_inline("builtin")` bodies. Each builtin callable a compile-time
//! call applies ([`comptime_validation::applicable_declarations`]) is
//! folded once, at its declaration, into the parameter expression a call
//! substitutes its arguments into ([`Checker::called_application`]), as
//! upstream's `SharedState::foldInlineBuiltinFunction` clones the body with
//! a call's operands substituted. An `__init__`'s body folds to the fields
//! it stores, which a call builds into the struct value it constructs. A body construct the pin's fold rejects
//! is rejected at the declaration, called or not, with the pin's message.
//! The body's operators are read by the one compile-time builder, so
//! `twice(n)` over `return n + n` and `n + n` spelled in place are one
//! expression.

use super::comptime_validation::{ApplicableDeclaration, BuiltinAssertions, FoldedBody};
use super::demand::{Demand, DemandDriver};
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::{InfixOp, PrefixOp};
use mojito_dialect::declaration::InlineLevel;
use mojito_dialect::kgen::param::conversion::materialized;
use mojito_dialect::kgen::param::domain::value_type;
use mojito_dialect::kgen::param::struct_value::{apply, construction, field, struct_value};
use mojito_dialect::kgen::param::value::typed_constant;
use mojito_dialect::kgen::param::{PayloadField, PayloadNode};
use mojito_dialect::kgen::types::NoneType;
use mojito_dialect::lit::types::StructType;
use mojito_types::mlir::{MlirLowering, MlirOp, PopOp};
use mojito_types::param_expr::{ParamKind, ParamOp};
use std::collections::BTreeSet;

/// The builtin callables of the module being checked whose bodies have not
/// folded, by [`ApplicableFunction::owner`], from the module-constant folds
/// before the shells, once the module's applicable callables are listed,
/// until the builtin-folds phase's fold loop ends: a call applying one
/// demands its fold ([`super::demand::Demand::Fold`]), as upstream folds a
/// builtin when a call of it is built, whatever declaration builds the call.
///
/// [`ApplicableFunction::owner`]: comptime_validation::ApplicableFunction::owner
#[derive(Default)]
pub(super) struct BuiltinFolds {
    /// Each pending callable's owner, with the family name it is listed
    /// under.
    pending: HashMap<String, String>,
    /// The pending callables that fold in no phase, and a call of which
    /// demands nothing: a body that calls an ordinary callable, and one
    /// whose demanded fold did not fold, whose call stays a call, as at the
    /// pin.
    deferred: HashSet<String>,
    /// The callables whose bodies were scanned for ordinary calls, by a
    /// fold demanded before the builtin-folds phase or by that phase.
    scanned: HashSet<String>,
    /// The folds demanded since the last [`Self::take_demands`].
    demanded: RefCell<BTreeSet<String>>,
}

impl BuiltinFolds {
    /// Records a demand for `function`'s fold when it is a pending builtin
    /// of the module: a call applied it before its body folded.
    pub(super) fn record(&self, function: &comptime_validation::ApplicableFunction) {
        let owner = function.owner();
        if function.inline == InlineLevel::Builtin
            && function.is_local()
            && self.pending.contains_key(owner)
            && !self.deferred.contains(owner)
        {
            self.demanded.borrow_mut().insert(owner.to_string());
        }
    }

    /// The folds demanded since the last call.
    pub(super) fn take_demands(&self) -> BTreeSet<String> {
        std::mem::take(&mut *self.demanded.borrow_mut())
    }

    /// Whether the callable `owner` names is pending and may fold.
    fn foldable(&self, owner: &str) -> bool {
        self.pending.contains_key(owner) && !self.deferred.contains(owner)
    }
}

impl Checker<'_> {
    /// Make every `@always_inline("builtin")` body `stmts` declare pending
    /// ([`BuiltinFolds`]) once the module's applicable callables are listed,
    /// before its constants fold, so a call applying one demands its fold
    /// from the first declaration that builds such a call on.
    pub(super) fn open_builtin_folds(&mut self, stmts: &[Stmt]) {
        self.builtin_procedures = builtin_procedures(stmts);
        let pending = self
            .foldable_declarations(stmts)
            .into_iter()
            .map(|declaration| (declaration.function.owner().to_string(), declaration.name))
            .collect();
        self.builtin_folds = BuiltinFolds {
            pending,
            ..BuiltinFolds::default()
        };
    }

    /// Open the builtin-folds phase over `stmts`: reject a builtin receiver
    /// the pin rejects, judge each pending body no earlier fold scanned for
    /// calls of an ordinary callable, and mark the builtins whose fold
    /// drops a `comptime assert`.
    pub(super) fn prepare_builtin_folds(
        &mut self,
        stmts: &[Stmt],
        driver: &mut DemandDriver<'_>,
    ) -> Result<(), TypeError> {
        if let Some(error) = self.builtin_convention_rejection(stmts) {
            return Err(error);
        }
        let declarations = self.foldable_declarations(stmts);
        for declaration in &declarations {
            let owner = declaration.function.owner();
            if self.builtin_folds.pending.contains_key(owner)
                && !self.builtin_folds.scanned.contains(owner)
            {
                let calls = self.with_demands(driver, None, |checker| {
                    Ok(checker.ordinary_calls(declaration))
                })?;
                self.record_ordinary_calls(owner, calls.unwrap_or_default());
            }
        }
        self.mark_asserting_builtins(&declarations);
        Ok(())
    }

    /// Fold every `@always_inline("builtin")` body `stmts` declare that no
    /// call demanded into its callable's [`ApplicableFunction`] entry,
    /// callee first: a body that calls a builtin still unfolded waits for
    /// it, and one in a cycle, or one over a construct outside the fold (a
    /// host-implemented callee), keeps the application a call denotes. A
    /// static method's body is folded and judged in its struct's scope.
    /// The first body the pin rejects is the error. No call demands a fold
    /// afterwards.
    ///
    /// [`ApplicableFunction`]: comptime_validation::ApplicableFunction
    pub(super) fn fold_builtin_bodies(
        &mut self,
        stmts: &[Stmt],
        driver: &mut DemandDriver<'_>,
    ) -> Result<(), TypeError> {
        let declarations = self.foldable_declarations(stmts);
        for declaration in &declarations {
            let judge = |checker: &Self| {
                checker
                    .applicable_signature_rejection(declaration)
                    .or_else(|| checker.builtin_body_rejection(declaration))
            };
            let rejection = self.with_demands(driver, None, |checker| {
                Ok(checker
                    .in_owner_scope(declaration, |checker| judge(checker))
                    .unwrap_or_else(|| judge(checker)))
            })?;
            if let Some(error) = rejection {
                return Err(error);
            }
        }
        let mut pending: Vec<&ApplicableDeclaration<'_>> = declarations.iter().collect();
        loop {
            let mut progressed = false;
            let mut waiting = Vec::with_capacity(pending.len());
            for declaration in pending {
                let owner = declaration.function.owner();
                if !self.builtin_folds.pending.contains_key(owner) {
                    progressed = true;
                } else if !self.builtin_folds.foldable(owner) {
                    waiting.push(declaration);
                } else if self.fold_declaration(driver, declaration)? {
                    progressed = true;
                } else {
                    waiting.push(declaration);
                }
            }
            pending = waiting;
            if !progressed {
                self.builtin_folds = BuiltinFolds::default();
                return Ok(());
            }
        }
    }

    /// Fold the builtin body a call demanded, the callable `owner` names,
    /// over its registered signature, as upstream folds a builtin when a
    /// call of it is built. A fold already under way is left to its own
    /// attempt, and one that does not fold settles unfolded
    /// ([`BuiltinFolds::deferred`]): its call stays a call.
    pub(super) fn serve_fold(
        &mut self,
        driver: &mut DemandDriver<'_>,
        owner: &str,
    ) -> Result<(), TypeError> {
        if !self.builtin_folds.foldable(owner) || !driver.begin(Demand::Fold(owner.to_string())) {
            return Ok(());
        }
        let folded = self.serve_demanded_fold(driver, owner);
        driver.end();
        if !folded? {
            self.builtin_folds.deferred.insert(owner.to_string());
        }
        Ok(())
    }

    /// Record a run-time call `expr` of a builtin callable whose every
    /// argument is a compile-time value as the parameter value its folded body
    /// denotes over them, as upstream's parser folds such a call where it
    /// builds it (`foldInlineBuiltinFunction`): the call is a constant, never
    /// instantiated, so the body's `comptime assert`, which the fold drops, is
    /// not judged (`checked[-1](1)`). A call with a run-time argument
    /// (`checked[-1](x)`) stays a call, which the instance judges, and so does
    /// one whose value is of a numeric literal type (`(12).__neg__()`), whose
    /// recorded value the emitter does not materialize.
    pub(super) fn record_folded_builtin_call(&self, expr: &Expr) -> Result<(), TypeError> {
        if !self.crosses_to_runtime() {
            return Ok(());
        }
        let spelling = match &expr.kind {
            ExprKind::Call { name, .. } => name.as_str(),
            ExprKind::MethodCall { method, .. } => method.as_str(),
            ExprKind::Invoke { callee, .. } => match &callee.kind {
                ExprKind::Member { field, .. } => field.as_str(),
                _ => return Ok(()),
            },
            _ => return Ok(()),
        };
        if !self.spells_asserting_builtin(spelling) || self.reads_run_time_value(expr) {
            return Ok(());
        }
        let span = expr.source_span();
        let cached = self.folded_builtin_calls.borrow().get(&span).cloned();
        let folded = cached.unwrap_or_else(|| {
            // Whether the call folds is a query: a build it discards leaves
            // no fact behind, a lifted operand among them, as upstream
            // evaluates nothing at compile time it was not asked to. A
            // fold it keeps is built again for its facts.
            let fold = || {
                let _position = self.comptime_position();
                self.applies_folded_builtin(expr)
                    .then(|| self.called_application(expr))
                    .flatten()
                    .filter(|value| {
                        !matches!(value.kind(), ParamKind::Apply { .. })
                            && !(self.applied_key(Some(value.clone())))
                                .and_then(|value| self.value_type(value))
                                .is_some_and(|ty| ty.is_numeric_literal(self.ctx))
                    })
            };
            let folded = self.probe(fold).and_then(|_| fold());
            self.folded_builtin_calls
                .borrow_mut()
                .insert(span.clone(), folded.clone());
            folded
        });
        match folded {
            Some(value) => self.record_member_value(span, held(self.seam.key(&value))?),
            None => Ok(()),
        }
    }

    /// Whether `expr` reads a run-time value, so no call in it is a fold:
    /// a name that denotes no parameter expression (a local `var`, an
    /// argument, `self`), a local `comptime` binding of an application,
    /// which each read materializes rather than folds
    /// ([`Self::local_comptime_application`]), or a call below `expr` the
    /// check did not fold (`make()` of `Int(make().length)`), whose result
    /// upstream's fold never sees as a constant and whose run it keeps; a
    /// builtin's application over parameter operands (`a.eq(a)` of
    /// `b + a.eq(a)`) is one the fold reads, as upstream's parser folds it. The
    /// cheap test a run-time fold makes before selecting its callee. A call
    /// spelled in a bracket is a compile-time one.
    pub(super) fn reads_run_time_value(&self, expr: &Expr) -> bool {
        struct RunTimeRead<'a> {
            checker: &'a Checker<'a>,
            root: *const Expr,
            constant: HashSet<*const Expr>,
            found: bool,
        }
        /// The nodes a walk visits, each compile-time.
        struct Constant<'s>(&'s mut HashSet<*const Expr>);
        impl mojito_ast::visit::Visitor for Constant<'_> {
            fn visit_expr(&mut self, expr: &Expr) {
                self.0.insert(std::ptr::from_ref(expr));
            }
        }
        impl mojito_ast::visit::Visitor for RunTimeRead<'_> {
            fn visit_expr(&mut self, expr: &Expr) {
                if self.found {
                    return;
                }
                let at = std::ptr::from_ref(expr);
                let param_args = match &expr.kind {
                    ExprKind::Call { param_args, .. } | ExprKind::Invoke { param_args, .. } => {
                        Some(param_args.as_slice())
                    }
                    ExprKind::MethodCall { .. } => Some([].as_slice()),
                    _ => None,
                };
                if let Some(param_args) = param_args
                    && !self.constant.contains(&at)
                {
                    let folded = at != self.root && self.checker.is_parameter_value_read(expr);
                    // Whether the callee is a builtin is a query, which
                    // leaves no fact behind.
                    if at != self.root
                        && !folded
                        && !self.checker.probe(|| self.checker.applies_builtin(expr))
                    {
                        self.found = true;
                        return;
                    }
                    let mut constant = Constant(&mut self.constant);
                    if folded {
                        mojito_ast::visit::walk_expr(&mut constant, expr);
                    } else {
                        for argument in param_args {
                            mojito_ast::visit::walk_param_arg(&mut constant, argument);
                        }
                    }
                }
                self.found = matches!(&expr.kind, ExprKind::Identifier(name)
                    if self.checker.binds(name)
                        && self.checker.compile_dependent_ct_expr(expr).is_err()
                        || self.checker.local_comptime_application(name).is_some());
            }
        }
        let _position = self.comptime_position();
        let mut read = RunTimeRead {
            checker: self,
            root: std::ptr::from_ref(expr),
            constant: HashSet::new(),
            found: false,
        };
        mojito_ast::visit::walk_expr(&mut read, expr);
        read.found
    }

    /// Whether a call spelled `spelling` (`f`, `plus` of `G[1].plus`, `SIMD`
    /// of a construction) may reach a builtin callable, the module's own or
    /// an imported one, whose body holds a `comptime assert` its fold drops
    /// ([`folded_spellings`]). Only the families so spelled resolve, once
    /// per spelling.
    pub(super) fn spells_asserting_builtin(&self, spelling: &str) -> bool {
        if let Some(&asserting) = self.asserting_builtin_spellings.borrow().get(spelling) {
            return asserting;
        }
        let spelled = |family: &str| folded_spellings(family).iter().any(|own| own == spelling);
        let asserting = self
            .applicable_functions
            .own()
            .iter()
            .filter(|(family, _)| spelled(family))
            .any(|(_, overloads)| {
                overloads
                    .iter()
                    .any(|function| function.assertions == BuiltinAssertions::Dropped)
            })
            || self
                .folded_builtins
                .keys()
                .filter(|symbol| spelled(&comptime_validation::listed_name(symbol)))
                .any(|symbol| {
                    self.folded_builtins
                        .get(symbol)
                        .is_some_and(comptime_validation::FoldedBuiltin::asserts)
                });
        self.asserting_builtin_spellings
            .borrow_mut()
            .insert(spelling.to_string(), asserting);
        asserting
    }

    /// The pin's rejection of a builtin callable's signature, whose fold
    /// takes every argument by value in a register: a variadic parameter, a
    /// `mut`, `var`, `ref`, or `deinit` one, or a parameter or result whose
    /// type (`tys`, one per parameter) is not trivially register-passable.
    /// `None` for any callable not declared builtin; its receiver is
    /// [`Self::fold_builtin_bodies`]' to judge.
    pub(super) fn builtin_signature_rejection(
        &self,
        decorators: &[mojito_ast::ast::Decorator],
        params: &[mojito_ast::ast::FnParam],
        tys: &[Ty],
        result: &Ty,
    ) -> Option<TypeError> {
        if !matches!(InlineLevel::of(decorators), Ok(InlineLevel::Builtin)) {
            return None;
        }
        let in_register = |ty: &Ty| self.passes_in_register(self.asked(ty));
        let by_value = |param: &mojito_ast::ast::FnParam, ty: &Ty| {
            param.kind == mojito_ast::ast::ParamKind::Regular
                && matches!(
                    param.convention,
                    None | Some(ArgConvention::Imm | ArgConvention::Out)
                )
                && in_register(ty)
        };
        let result_by_value = self.asked(result).isa::<NoneType>(self.ctx) || in_register(result);
        (params
            .iter()
            .zip(tys)
            .any(|(param, ty)| !by_value(param, ty))
            || !result_by_value)
            .then(|| builtin_rejection("does not support this argument convention"))
    }

    /// The pin's rejection of the calls of a body `decorators` declare
    /// builtin, judged over what the body's check resolved, as upstream's
    /// `foldInlineBuiltinFunction` walks the body's ops in order: the first
    /// call, its arguments' before it, that passes an argument by reference
    /// to its callee ([`Self::passes_by_reference`]), or that calls a
    /// callable no overload of which is builtin
    /// ([`Checker::builtin_ordinary_calls`]).
    pub(super) fn builtin_call_rejection(
        &self,
        decorators: &[mojito_ast::ast::Decorator],
        body: &[Stmt],
    ) -> Option<TypeError> {
        struct Calls<'a> {
            checker: &'a Checker<'a>,
            /// Each rejected call's source range and rejection, in source
            /// order, an enclosing call before the calls in its arguments.
            rejected: Vec<(mojito_common::token::Span, TypeError)>,
        }
        impl mojito_ast::visit::Visitor for Calls<'_> {
            fn visit_expr(&mut self, expr: &Expr) {
                let (name, args) = match &expr.kind {
                    ExprKind::Call { name, args, .. } => (Some(name.as_str()), args),
                    ExprKind::MethodCall { args, .. } => (None, args),
                    ExprKind::Invoke { callee, args, .. }
                        if matches!(callee.kind, ExprKind::Member { .. }) =>
                    {
                        (None, args)
                    }
                    _ => return,
                };
                let span = expr.source_span();
                let rejection = if self.checker.passes_by_reference(&span, name, args) {
                    Some(builtin_rejection(
                        "does not support MLIR operation lit.ref.immut",
                    ))
                } else {
                    self.checker
                        .builtin_ordinary_calls
                        .contains(&span)
                        .then(non_builtin_call)
                };
                self.rejected
                    .extend(rejection.map(|error| (expr.span, error)));
            }
        }
        if !matches!(InlineLevel::of(decorators), Ok(InlineLevel::Builtin)) {
            return None;
        }
        let mut calls = Calls {
            checker: self,
            rejected: Vec::new(),
        };
        mojito_ast::visit::walk_block(&mut calls, body);
        let mut first: Option<(mojito_common::token::Span, TypeError)> = None;
        for (range, error) in calls.rejected {
            let evaluated_first = first
                .as_ref()
                .is_none_or(|((start, end), _)| *start <= range.0 && range.1 <= *end);
            if evaluated_first {
                first = Some((range, error));
            }
        }
        first.map(|(_, error)| error)
    }

    /// `f` run where each argument slot of `declaration`'s registered
    /// signature ([`Self::registered_slots`]) is a binder of its own
    /// ([`super::annotations::builtin_body_binder`]) under the slot's
    /// name, in a parameter scope opened at the level `f` receives, within
    /// its struct's member scope ([`Self::in_owner_scope`]).
    pub(super) fn in_argument_scope<T>(
        &mut self,
        declaration: &ApplicableDeclaration<'_>,
        f: impl FnOnce(&mut Self, usize) -> T,
    ) -> Option<T> {
        self.in_owner_scope(declaration, |checker| {
            let slots = checker.registered_slots(declaration, checker.self_type())?;
            checker.push_param_scope(&slots).ok()?;
            let level = checker.param_depth() - 1;
            checker.local_comptime_parameters.push(HashMap::new());
            checker.local_comptime_list_types.push(HashMap::new());
            let result = f(checker, level);
            checker.local_comptime_parameters.pop();
            checker.local_comptime_list_types.pop();
            checker.pop_param_scope();
            Some(result)
        })
        .flatten()
    }

    /// The argument slots of `declaration` over its registered signature,
    /// `self` and a `Self` parameter typed `owner`, as upstream's fold binds
    /// the resolved callee's own signature: its declared binders and each
    /// runtime parameter's type as the signature registered them
    /// ([`comptime_validation::binder_slots`]), in the order a call's
    /// contract applies them. `None` while the signature has not
    /// registered, which demands it ([`super::demand::Demand::Methods`],
    /// [`super::demand::Demand::Function`]).
    fn registered_slots(
        &self,
        declaration: &ApplicableDeclaration<'_>,
        owner: Option<&Ty>,
    ) -> Option<TableParams> {
        use mojito_checked::checked::{AnnotationSite, GenericSite};
        let site = declaration.function.site()?;
        let Some(list) = self.generic_parameters.borrow().get(site).copied() else {
            match (declaration.owner, declaration.method) {
                (Some(statement), Some(method)) => {
                    let group = super::calls::lifecycle_method_name(method);
                    overload_support::struct_declaration(statement)
                        .and_then(|declared| self.structs.get(declared.name))
                        .map(|info| info.methods.get(group));
                }
                _ => self.demand_function(&declaration.name),
            }
            return None;
        };
        let param_site = |param: usize| match site {
            GenericSite::Function {
                module,
                declaration,
                syntax,
            } => Some(AnnotationSite::FunctionParam {
                module: module.clone(),
                declaration: *declaration,
                syntax: *syntax,
                param,
            }),
            GenericSite::Method {
                module,
                declaration,
                method,
            } => Some(AnnotationSite::MethodParam {
                module: module.clone(),
                declaration: declaration.clone(),
                method: *method,
                param,
            }),
            GenericSite::Struct { .. } => None,
        };
        let types = self.declaration_types.borrow();
        let params = declaration
            .params
            .iter()
            .enumerate()
            .filter(|(_, param)| !mojito_ast::ast::DeclaredParam::is_named_result(*param))
            .map(|(index, param)| {
                let ty = types.get(&param_site(index)?)?;
                (param.kind == mojito_ast::ast::ParamKind::Regular)
                    .then_some((param.name.as_str(), *ty))
            })
            .collect::<Option<Vec<_>>>()?;
        let receiver = if declaration.function.takes_self() {
            Some(("self", self.type_handle(owner?).ok()?))
        } else {
            None
        };
        let declared = list.dyn_cast::<GeneratorType>(self.ctx)?;
        let slots = comptime_validation::binder_slots(
            self.ctx,
            declaration.function.owner(),
            &DeclaredParams::new(self.ctx, &declared),
            receiver,
            params,
        );
        Some(TableParams::of(self.ctx, slots.ok()?))
    }

    /// The `@always_inline("builtin")` callables `stmts` declare that fold
    /// a body: a callable with a collector folds none, and a call stays its
    /// application, which the elaborator runs.
    fn foldable_declarations<'a>(&self, stmts: &'a [Stmt]) -> Vec<ApplicableDeclaration<'a>> {
        self.listed_declarations(stmts)
            .into_iter()
            .filter(|declaration| declaration.function.inline == InlineLevel::Builtin)
            .filter(|declaration| !declaration.function.has_collector())
            .collect()
    }

    /// [`Self::serve_fold`] once its fold has begun: fold the callable
    /// `owner` names, returning whether it folded.
    fn serve_demanded_fold(
        &mut self,
        driver: &mut DemandDriver<'_>,
        owner: &str,
    ) -> Result<bool, TypeError> {
        let stmts = driver.stmts();
        let listed = |checker: &Self| {
            checker
                .listed_declarations(stmts)
                .into_iter()
                .find(|declaration| declaration.function.owner() == owner)
        };
        let Some(declaration) = listed(self) else {
            return Ok(false);
        };
        if !self.builtin_folds.scanned.contains(owner)
            && !self.scan_demanded_fold(driver, &declaration)?
        {
            return Ok(false);
        }
        self.fold_declaration(driver, &declaration)
    }

    /// Fold `declaration`'s body into its entry, serving what the fold
    /// demands, returning whether it folded: a body applying a builtin
    /// still unfolded waits. Each attempt is typed inside a probe, as
    /// upstream's fold clones the callee's emitted body and writes nothing
    /// to it, so the body's own check reads no fact the fold typed; a
    /// declaration a demand registers is registered outside it.
    fn fold_declaration(
        &mut self,
        driver: &mut DemandDriver<'_>,
        declaration: &ApplicableDeclaration<'_>,
    ) -> Result<bool, TypeError> {
        let folded = self.with_demands(driver, None, |checker| {
            Ok(checker.probe_mut(|checker| checker.folded_builtin_body(declaration)))
        })?;
        let unfolded = self.unfolded_builtin_symbols();
        let Some(body) = folded.filter(|body| !applies_any(self.ctx, body, &unfolded)) else {
            return Ok(false);
        };
        if let Some(entry) = self.applicable_entry(declaration) {
            entry.folded_body = Some(body);
        }
        self.builtin_folds
            .pending
            .remove(declaration.function.owner());
        Ok(true)
    }

    /// Scan `declaration`'s body, whose fold a call demanded before the
    /// builtin-folds phase scanned it, for calls of an ordinary callable in
    /// its struct's scope, its shell served first, returning whether it
    /// may fold: a body that calls one folds in no phase, and the
    /// builtin-folds phase judges it. A struct whose shell does not register
    /// yet leaves the body to that phase.
    fn scan_demanded_fold(
        &mut self,
        driver: &mut DemandDriver<'_>,
        declaration: &ApplicableDeclaration<'_>,
    ) -> Result<bool, TypeError> {
        if let Some(owner) = declaration
            .owner
            .and_then(overload_support::struct_declaration)
        {
            self.serve_shell(driver, owner.name)?;
        }
        let Some(calls) = self
            .with_demands(driver, None, |checker| {
                Ok(checker.in_owner_scope(declaration, |checker| {
                    checker
                        .body_operations(declaration, declaration.body)
                        .map(|(_, calls)| calls)
                }))
            })?
            .flatten()
        else {
            return Ok(false);
        };
        let owner = declaration.function.owner();
        let foldable = calls.is_empty();
        self.record_ordinary_calls(owner, calls);
        Ok(foldable)
    }

    /// The calls of an ordinary callable `declaration`'s body makes
    /// ([`Self::body_operations`]), in its struct's scope once its shell
    /// registers; `None` while its signature has not registered.
    fn ordinary_calls(
        &mut self,
        declaration: &ApplicableDeclaration<'_>,
    ) -> Option<Vec<SourceSpan>> {
        let scan = |checker: &Self| {
            checker
                .body_operations(declaration, declaration.body)
                .map(|(_, calls)| calls)
        };
        self.in_owner_scope(declaration, |checker| scan(checker))
            .unwrap_or_else(|| scan(self))
    }

    /// Record the calls of an ordinary callable the body of the builtin
    /// `owner` names makes, scanned once: a body making any is deferred.
    fn record_ordinary_calls(&mut self, owner: &str, calls: impl IntoIterator<Item = SourceSpan>) {
        let mut calls = calls.into_iter().peekable();
        if calls.peek().is_some() {
            self.builtin_folds.deferred.insert(owner.to_string());
            self.builtin_ordinary_calls.extend(calls);
        }
        self.builtin_folds.scanned.insert(owner.to_string());
    }

    /// The symbols of the pending builtin callables ([`BuiltinFolds`]) that
    /// have one: a body applying one keeps its application.
    fn unfolded_builtin_symbols(&self) -> HashSet<String> {
        self.builtin_folds
            .pending
            .iter()
            .filter_map(|(owner, family)| {
                self.applicable_functions
                    .get(family)?
                    .iter()
                    .find(|function| function.is_local() && function.owner() == owner)?
                    .symbol()
                    .map(str::to_string)
            })
            .collect()
    }

    /// Mark each of `declarations` whose body holds a `comptime assert`,
    /// or calls a builtin callable so marked, as the pin's fold of a call
    /// drops the assertion of every builtin it inlines
    /// ([`ApplicableFunction::assertions`]). A callee is known by the
    /// name the call spells, so a call of an overload sharing it marks too,
    /// which only folds a call whose value its instance computes alike.
    ///
    /// [`ApplicableFunction::assertions`]: comptime_validation::ApplicableFunction
    fn mark_asserting_builtins(&mut self, declarations: &[ApplicableDeclaration<'_>]) {
        let mut unmarked: Vec<_> = declarations.iter().collect();
        loop {
            let before = unmarked.len();
            unmarked.retain(|declaration| {
                let asserts = declaration
                    .body
                    .iter()
                    .any(|statement| matches!(statement.kind, StmtKind::ComptimeAssert { .. }))
                    || call_spellings(declaration.body)
                        .iter()
                        .any(|spelling| self.spells_asserting_builtin(spelling));
                if asserts && let Some(entry) = self.applicable_entry(declaration) {
                    entry.assertions = BuiltinAssertions::Dropped;
                }
                !asserts
            });
            self.asserting_builtin_spellings.borrow_mut().clear();
            if unmarked.len() == before {
                return;
            }
        }
    }

    /// The pin's rejection of a builtin method's receiver, judged for every
    /// builtin member `stmts` declare, applicable or not: a `mut`, `var`,
    /// `ref`, or `deinit` `self`, or any `self` (an `__init__`'s `out self`
    /// included) of a struct that is not trivially register-passable.
    fn builtin_convention_rejection(&mut self, stmts: &[Stmt]) -> Option<TypeError> {
        stmts.iter().find_map(|statement| {
            let StmtKind::Struct { methods, .. } = &statement.kind else {
                return None;
            };
            let builtin: Vec<_> = methods
                .iter()
                .filter(|method| {
                    method.has_self
                        && matches!(
                            InlineLevel::of(&method.decorators),
                            Ok(InlineLevel::Builtin)
                        )
                })
                .collect();
            if builtin.is_empty() {
                return None;
            }
            let trivial = self
                .in_struct_scope(statement, |checker| {
                    checker.self_ty.clone().is_some_and(|self_ty| {
                        checker.is_trivial_register_passable(self_ty.handle())
                    })
                })
                .unwrap_or(true);
            builtin
                .iter()
                .any(|method| {
                    !trivial
                        || matches!(
                            method.self_convention,
                            Some(
                                ArgConvention::Mut
                                    | ArgConvention::Var
                                    | ArgConvention::Ref
                                    | ArgConvention::Deinit
                            )
                        )
                })
                .then(|| builtin_rejection("does not support this argument convention"))
        })
    }

    /// [`Self::builtin_signature_rejection`] of an applicable `declaration`,
    /// judged before its body, as the pin judges a signature first: a
    /// run-time argument slot or a result whose type is not trivially
    /// register-passable.
    fn applicable_signature_rejection(
        &self,
        declaration: &ApplicableDeclaration<'_>,
    ) -> Option<TypeError> {
        let slots = self.registered_slots(declaration, self.self_type())?;
        let result = match declaration.function.result() {
            result if result.is_self_annotation() => self.self_type().cloned(),
            result => {
                (self.ty_from_anno(result).ok()).and_then(|result| self.held_type(result).ok())
            }
        };
        let runtime = declaration
            .params
            .iter()
            .filter(|param| !mojito_ast::ast::DeclaredParam::is_named_result(*param))
            .count()
            + usize::from(declaration.function.takes_self());
        let slots = slots.generator(self.ctx);
        let slots = DeclaredParams::new(self.ctx, &slots);
        let runtime = slots.params().len().checked_sub(runtime)?;
        let by_value = slots.params()[runtime..]
            .iter()
            .filter_map(slot_ty)
            .chain(
                result
                    .as_ref()
                    .filter(|_| !declaration.function.constructs())
                    .map(|ty| self.asked(ty)),
            )
            .all(|ty| ty.isa::<NoneType>(self.ctx) || self.passes_in_register(ty));
        (!by_value).then(|| builtin_rejection("does not support this argument convention"))
    }

    /// Whether a builtin callable's fold takes a `ty` argument by value in
    /// a register: `ty` is trivially register-passable.
    fn passes_in_register(&self, ty: AstType) -> bool {
        self.is_trivial_register_passable(ty)
            || self.conforms_to(ty, LangItem::TrivialRegisterPassable.linked())
    }

    /// Whether the call at `span` passes one of its arguments by reference
    /// to the parameters its resolved callee declares, as upstream binds a
    /// `lit.ref.immut` to it: an argument its positional collector takes
    /// (`print(n)`, `g(n)` over `g(*xs: Int)`). A spelled construction is
    /// judged at the initializer it calls.
    fn passes_by_reference(&self, span: &SourceSpan, name: Option<&str>, args: &[Expr]) -> bool {
        let site = self
            .emitter
            .borrow()
            .construction(span)
            .map_or_else(|| span.clone(), Expr::source_span);
        self.declared_collector(&site, name)
            .is_some_and(|positional| args.len() > positional)
    }

    /// How many positional arguments the regular parameters of the callee
    /// the check resolved at `site` take before its positional collector
    /// takes the rest, if it declares one: the struct method its target
    /// names, else the function `name` binds, the overload its target names
    /// among several.
    fn declared_collector(&self, site: &SourceSpan, name: Option<&str>) -> Option<usize> {
        let target = self
            .fact(site, |facts| facts.overload_target.as_ref())
            .or_else(|| {
                self.fact(site, |facts| facts.selected_call.as_ref())
                    .map(|call| call.target)
            });
        let method = target.as_deref().and_then(|target| {
            let (owner, _) = mojito_symbol::symbol::split_method_symbol(target)?;
            let (method, qualifier) = mojito_symbol::symbol::method_of_symbol(owner, target)?;
            let owner = mojito_symbol::symbol::specialization_template(owner).unwrap_or(owner);
            let overloads = self.structs.get(owner)?.methods.get(method)?;
            let self_ty = self.self_instance_ty(owner);
            overloads
                .iter()
                .find(|sig| {
                    mojito_symbol::symbol::overload_qualifier(&method_lowered_name(
                        self.ctx, owner, method, sig, self_ty,
                    )) == qualifier
                })
                .or_else(|| overloads.first().filter(|_| overloads.len() == 1))
        });
        if let Some(sig) = method {
            return sig
                .variadic
                .as_ref()
                .map(|_| sig.variadic_index.unwrap_or(sig.arguments.len()));
        }
        let name = name?;
        let callee = match self.lookup_overloads(name) {
            Some(candidates) => candidates.into_iter().find(|candidate| {
                target.is_some()
                    && callable_lowered_name(self.ctx, name, *candidate).as_deref()
                        == target.as_deref()
            })?,
            None => self.lookup(name)?,
        };
        mojito_dialect::call_contract::CalleeSignature::of_value(
            self.ctx,
            &callee.callable(self.ctx)?,
        )?
        .layout
        .variadic
    }

    /// The pin's rejection of a builtin body that its statements show: a
    /// `raises` declaration, an early `return`, a statement `if` or a loop,
    /// a `var` reassigned after its initializer, or an operator the fold
    /// cannot inline (`//`, `%`, or `**` over `Int`, a `FloatLiteral`
    /// operand converted to `Float64`). From the first statement calling a
    /// callable no overload of which is builtin on, the body is judged at
    /// its body check instead ([`Self::builtin_call_rejection`]).
    fn builtin_body_rejection(&self, declaration: &ApplicableDeclaration<'_>) -> Option<TypeError> {
        if declaration.function.raises() {
            return Some(builtin_rejection(
                "does not support this argument convention",
            ));
        }
        let reassigned: HashSet<&str> = declaration
            .body
            .iter()
            .filter_map(|statement| match &statement.kind {
                StmtKind::Assign { name, .. } => Some(name.as_str()),
                StmtKind::AugAssign { place, .. } => match &place.kind {
                    ExprKind::Identifier(name) => Some(name.as_str()),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        let last = declaration.body.len().saturating_sub(1);
        for (index, statement) in declaration.body.iter().enumerate() {
            let rejection = match &statement.kind {
                StmtKind::VarDecl { name, .. } if reassigned.contains(name.as_str()) => {
                    Some(builtin_rejection("could not resolve operand value"))
                }
                StmtKind::Return(_) if index != last => Some(early_return()),
                // A guard's `else` leaves the body early.
                StmtKind::Guard { .. } => Some(early_return()),
                StmtKind::If { .. } => Some(if returns(std::slice::from_ref(statement)) {
                    early_return()
                } else {
                    builtin_rejection("can only handle single-result if")
                }),
                StmtKind::While { .. } => Some(builtin_rejection(
                    "does not support MLIR operation lit.loop",
                )),
                StmtKind::For { .. } => Some(non_builtin_call()),
                _ => {
                    let (operator, calls) =
                        self.body_operations(declaration, std::slice::from_ref(statement))?;
                    if !calls.is_empty() {
                        return None;
                    }
                    operator.then(non_builtin_call)
                }
            };
            if rejection.is_some() {
                return rejection;
            }
        }
        None
    }

    /// The operations of `statements`, in `declaration`'s body, that the
    /// pin's fold cannot inline, as the body's syntax names them: whether
    /// one is an operator over a non-literal operand whose `SIMD` dunder is
    /// not builtin (`//`, `%`, or `**`: `SIMD.__floordiv__`, `__mod__`, and
    /// `__pow__`), or arithmetic or a comparison converting a
    /// `FloatLiteral` operand; and the calls of a callable no overload of
    /// which is builtin: an applicable function or static method
    /// (`h(n)`, `Self.ok(n)`, `G[1].ok(n)`), or a method of `self` or of a
    /// `Self` parameter (`self.ord()`).
    fn body_operations(
        &self,
        declaration: &ApplicableDeclaration<'_>,
        statements: &[Stmt],
    ) -> Option<(bool, Vec<SourceSpan>)> {
        struct Operations<'a> {
            checker: &'a Checker<'a>,
            /// The names of the body's operands typed `Self`.
            receivers: Vec<String>,
            /// The methods of the struct declaring the body.
            methods: &'a [mojito_ast::ast::Method],
            /// The name of the struct declaring the body, which `Self`
            /// constructs.
            owner: Option<&'a str>,
            /// The names of the body's operands typed `FloatLiteral`.
            float_literals: Vec<String>,
            operator: bool,
            calls: Vec<SourceSpan>,
        }
        impl Operations<'_> {
            /// Whether `operand` is a `FloatLiteral`: a literal, or an
            /// operand of that type.
            fn float_literal(&self, operand: &Expr) -> bool {
                match &operand.kind {
                    ExprKind::Float(_) => true,
                    ExprKind::Identifier(name) => self.float_literals.contains(name),
                    _ => false,
                }
            }

            /// Whether `object.method(...)` calls a method of a `Self`
            /// operand no overload of which is builtin.
            fn calls_ordinary_method(&self, object: &Expr, method: &str) -> bool {
                let ExprKind::Identifier(name) = &object.kind else {
                    return false;
                };
                let overloads: Vec<_> = self
                    .methods
                    .iter()
                    .filter(|declared| declared.name == method)
                    .collect();
                self.receivers.contains(name)
                    && !overloads.is_empty()
                    && overloads.iter().all(|declared| {
                        !matches!(
                            InlineLevel::of(&declared.decorators),
                            Ok(InlineLevel::Builtin)
                        )
                    })
            }
        }
        impl mojito_ast::visit::Visitor for Operations<'_> {
            fn visit_expr(&mut self, expr: &Expr) {
                let ordinary_call = match &expr.kind {
                    ExprKind::Infix(
                        op @ (InfixOp::FloorDiv | InfixOp::Mod | InfixOp::Pow),
                        left,
                        right,
                    ) => {
                        self.operator |= !(matches!(left.kind, ExprKind::Int(_))
                            && matches!(right.kind, ExprKind::Int(_)))
                            && op
                                .dunder()
                                .is_none_or(|dunder| !self.checker.simd_dunder_is_builtin(dunder));
                        false
                    }
                    ExprKind::Infix(
                        InfixOp::Add
                        | InfixOp::Sub
                        | InfixOp::Mul
                        | InfixOp::Div
                        | InfixOp::Eq
                        | InfixOp::Ne
                        | InfixOp::Lt
                        | InfixOp::Gt
                        | InfixOp::Le
                        | InfixOp::Ge,
                        left,
                        right,
                    ) => {
                        self.operator |= self.float_literal(left) != self.float_literal(right);
                        false
                    }
                    ExprKind::Call { name, .. } => self.checker.calls_ordinary_function(
                        self.owner.filter(|_| name == "Self").unwrap_or(name),
                    ),
                    ExprKind::MethodCall { object, method, .. } => {
                        self.checker.calls_ordinary_static_method(object, method)
                            || self.calls_ordinary_method(object, method)
                    }
                    ExprKind::Invoke { callee, .. } => match &callee.kind {
                        ExprKind::Member { object, field } => {
                            self.checker.calls_ordinary_static_method(object, field)
                                || self.calls_ordinary_method(object, field)
                        }
                        _ => false,
                    },
                    _ => false,
                };
                if ordinary_call {
                    self.calls.push(expr.source_span());
                }
            }
        }
        let (methods, owner) = match declaration.owner.map(|owner| &owner.kind) {
            Some(StmtKind::Struct { methods, name, .. }) => {
                (methods.as_slice(), Some(name.as_str()))
            }
            _ => (&[][..], None),
        };
        let slots = self.registered_slots(declaration, self.self_type())?;
        let declared = slots.generator(self.ctx);
        let declared = DeclaredParams::new(self.ctx, &declared);
        let named = |typed: &dyn Fn(AstType) -> bool| {
            (declared.params().iter())
                .filter(|slot| slot_ty(slot).is_some_and(typed))
                .map(|slot| slot.pog.name.clone())
                .collect()
        };
        let mut operations = Operations {
            checker: self,
            receivers: self.self_type().map_or_default(|self_ty| {
                let self_ty = self.asked(self_ty);
                named(&|ty| ty.is_equal_canon(self.ctx, self_ty))
            }),
            methods,
            owner,
            float_literals: named(&|ty| ty.is_float_literal(self.ctx)),
            operator: false,
            calls: Vec::new(),
        };
        mojito_ast::visit::walk_block(&mut operations, statements);
        Some((operations.operator, operations.calls))
    }

    /// Whether `SIMD` declares its `method` dunder builtin, as an operator
    /// over a non-literal operand calls it.
    fn simd_dunder_is_builtin(&self, method: &str) -> bool {
        self.listed_overloads(&format!("{}.{method}", LangItem::Simd.linked()))
            .iter()
            .any(|function| function.inline == InlineLevel::Builtin)
    }

    /// Whether a call of `method` on `object` applies a static method no
    /// overload of which is builtin, its struct spelled by name, by
    /// application, or as `Self`.
    fn calls_ordinary_static_method(&self, object: &Expr, method: &str) -> bool {
        self.applied_owner(object, method)
            .is_some_and(|(owner, _)| self.calls_ordinary_function(&format!("{owner}.{method}")))
    }

    /// Whether a call spelled `name` applies a callable no overload of which
    /// is builtin: a function, or a construction by a struct's `__init__`
    /// (a synthesized fieldwise one is never builtin).
    fn calls_ordinary_function(&self, name: &str) -> bool {
        if self.binding_scope(name).is_some_and(|scope| scope != 0) {
            return false;
        }
        let overloads = self.listed_overloads(name);
        !overloads.is_empty()
            && overloads
                .iter()
                .all(|function| function.inline != InlineLevel::Builtin)
    }

    /// The body of `declaration` as a parameter expression over the argument
    /// slots of its registered signature ([`Self::registered_slots`]): a docstring, a
    /// `var` or `comptime` binding, and a `comptime assert`, which the fold
    /// drops, may stand before the final `return`. An `__init__`'s body is
    /// the fields it stores instead ([`Self::folded_construction`]). `None`
    /// for any other statement, or an expression the compile-time builder
    /// does not read.
    fn folded_builtin_body(
        &mut self,
        declaration: &ApplicableDeclaration<'_>,
    ) -> Option<FoldedBody> {
        self.in_argument_scope(declaration, |checker, level| {
            if declaration.function.constructs() {
                return checker
                    .folded_construction(declaration, level)
                    .map(FoldedBody::Fields);
            }
            let self_ty = checker.self_type().cloned();
            if let Some(self_ty) = &self_ty {
                checker.bind_struct_slots(declaration, level, self_ty)?;
            }
            let result = match declaration.function.result() {
                result if result.is_self_annotation() => self_ty?,
                result => {
                    let result = checker.ty_from_anno(result).ok()?;
                    checker.held_type(result).ok()?
                }
            };
            checker
                .folded_statements(declaration.body, level, &result)
                .map(|value| FoldedBody::Value(value.into()))
        })
        .flatten()
    }

    /// Bind each argument slot of `declaration` typed `self_ty` (`self`, a
    /// `Self` parameter) at `level` to the struct value of its fields read
    /// off the slot, as upstream extracts a field of a struct-typed
    /// operand: the body reads them before its struct's field types are
    /// resolved, and a call's receiver replaces the slot under them.
    fn bind_struct_slots(
        &mut self,
        declaration: &ApplicableDeclaration<'_>,
        level: usize,
        self_ty: &Ty,
    ) -> Option<()> {
        let slots = self.registered_slots(declaration, Some(self_ty))?;
        let slots = slots.generator(self.ctx);
        let slots = DeclaredParams::new(self.ctx, &slots);
        let of_self = self.type_handle(self_ty).ok()?;
        let mut receivers = (slots.params().iter())
            .filter(|slot| slot_ty(slot).is_some_and(|ty| ty.is_equal_canon(self.ctx, of_self)))
            .peekable();
        if receivers.peek().is_none() {
            return Some(());
        }
        let fields = self.declared_fields(declaration)?;
        for slot in receivers {
            let operand = self.param_read(slot);
            let read = fields
                .iter()
                .map(|(name, ty)| {
                    Some(PayloadField {
                        name: name.clone(),
                        value: self.folded_field(operand, name, ty)?,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            let value = construction(self.ctx, read, operand);
            self.local_comptime_parameters
                .last_mut()?
                .insert(slot.pog.name.clone(), (level, value));
        }
        Some(())
    }

    /// The field `name`, of type `ty`, of the struct value `base`.
    fn folded_field(&self, base: ParamKey, name: &str, ty: &Ty) -> Option<ParamKey> {
        field(self.ctx, base, name, self.folded_kind(ty)?).ok()
    }

    /// The type a node whose value is a `ty` has.
    fn folded_kind(&self, ty: &Ty) -> Option<TypeHandle> {
        Some(value_type(self.ctx, self.type_handle(ty).ok()?.0))
    }

    /// The instance an initializer `declaration` constructs and its fields,
    /// in order, each with its type there: a refined initializer's `out
    /// self` annotation (`out self: Int` on `SIMD`), whose fields are the
    /// instance's, and otherwise `Self` with the declared fields.
    fn constructed_fields(
        &self,
        declaration: &ApplicableDeclaration<'_>,
    ) -> Option<(Ty, Vec<(String, Ty)>)> {
        let declared = self.declared_fields(declaration)?;
        let Some(refined) = declaration.function.refined_self() else {
            return Some((self.self_type()?.clone(), declared));
        };
        let refined = self.ty_from_anno(refined).ok()?;
        let refined = self.held_type(refined).ok()?;
        if let Some(storage) = mojito_types::types::simd_storage(&refined) {
            let fields = declared
                .into_iter()
                .map(|(name, _)| (name, storage.clone()));
            return Some((refined, fields.collect()));
        }
        let applied = (self.type_handle(&refined).ok()?).dyn_cast::<StructType>(self.ctx)?;
        let owner = applied.symbol.as_str();
        let owner = mojito_symbol::symbol::specialization_template(owner).unwrap_or(owner);
        let info = self.structs.get(owner)?;
        let params = info.params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let subst = SolvedTypes::of_instance(self.ctx, &params, &applied.args);
        let fields = (declared.into_iter())
            .map(|(name, ty)| {
                let ty = subst.rebound_type(self.ctx, self.type_handle(&ty).ok()?);
                Some((name, self.held_type(ty).ok()?))
            })
            .collect::<Option<_>>()?;
        Some((refined, fields))
    }

    /// The fields the struct declaring `declaration` declares, in order,
    /// each with its type, resolved in its member scope.
    fn declared_fields(
        &self,
        declaration: &ApplicableDeclaration<'_>,
    ) -> Option<Vec<(String, Ty)>> {
        let StmtKind::Struct { fields, .. } = &declaration.owner?.kind else {
            return None;
        };
        fields
            .iter()
            .map(|field| {
                let ty = self.ty_from_anno(&field.ty).ok()?;
                Some((field.name.clone(), self.held_type(ty).ok()?))
            })
            .collect()
    }

    /// `f` run in the member scope of the struct declaring `declaration`,
    /// where `Self` and its parameters are the struct's own binders, as the
    /// struct's members are checked; `None` when its shell is not yet
    /// registered.
    pub(super) fn in_owner_scope<T>(
        &mut self,
        declaration: &ApplicableDeclaration<'_>,
        f: impl FnOnce(&mut Self) -> T,
    ) -> Option<T> {
        match declaration.owner {
            Some(owner) => self.in_struct_scope(owner, f),
            None => Some(f(self)),
        }
    }

    /// `f` run in the member scope of the struct `statement` declares;
    /// `None` when its shell is not yet registered.
    fn in_struct_scope<T>(
        &mut self,
        statement: &Stmt,
        f: impl FnOnce(&mut Self) -> T,
    ) -> Option<T> {
        let (_, saved) = self
            .enter_struct_scope(&overload_support::struct_declaration(statement)?)
            .ok()?;
        let result = f(self);
        self.exit_struct_scope(saved);
        Some(result)
    }

    /// [`Self::folded_builtin_body`] over `body`, its bindings bound at
    /// `level`. A body with no result value folds to `None` once each of
    /// its statements does, as the pin folds `_simd_construction_checks`:
    /// a call of it over compile-time arguments is a constant, and its
    /// `comptime assert` is never judged. A returned initializer list
    /// (`return {}`) is typed against `result`, as the body's check types
    /// it, and folds as the construction that typing spells.
    fn folded_statements(&mut self, body: &[Stmt], level: usize, result: &Ty) -> Option<ParamKey> {
        if self.asked(result).isa::<NoneType>(self.ctx)
            && !matches!(
                body.last().map(|last| &last.kind),
                Some(StmtKind::Return(Some(_)))
            )
        {
            for statement in body {
                if !matches!(statement.kind, StmtKind::Return(None)) {
                    self.folded_leading_statement(statement, level)?;
                }
            }
            return self.ct_param(PayloadValue::None).ok();
        }
        let (last, leading) = body.split_last()?;
        for statement in leading {
            self.folded_leading_statement(statement, level)?;
        }
        let StmtKind::Return(Some(value)) = &last.kind else {
            return None;
        };
        match &value.kind {
            ExprKind::BraceLit(_) | ExprKind::InitializerList { .. } => {
                let instance = self.type_handle(result).ok()?;
                let construction = self.display_construction(value, instance)?.ok()?;
                self.infer_initializer_list(value, construction.clone(), instance, true)
                    .ok()?;
                self.applied_key(self.applied_call(&construction))
                    .filter(|value| self.is_folded_value_of(*value, result))
            }
            _ => self.builtin_value(value, result),
        }
    }

    /// The fields a builtin `__init__`'s body stores, in declaration order,
    /// over its argument slots, as upstream's fold reads the construction:
    /// each `self.f = e` stores `e`, a later store of a field replacing an
    /// earlier one, `self = e` stores every field of `e`, and a read of a stored
    /// field (`self.b = self.a + 1`) is the value stored. A docstring, a `var` or `comptime` binding, and a
    /// `comptime assert` may stand among the stores. `None` for any other
    /// statement (an augmented store, a store into a field's field), or a
    /// field the body leaves unstored.
    fn folded_construction(
        &mut self,
        declaration: &ApplicableDeclaration<'_>,
        level: usize,
    ) -> Option<Vec<(String, TableParam)>> {
        let self_ty = self.self_type()?.clone();
        let (constructed, declared) = self.constructed_fields(declaration)?;
        let symbol = self.listed_symbol(declaration)?;
        let declared_slots = self.registered_slots(declaration, Some(&self_ty))?;
        let declared_slots = declared_slots.generator(self.ctx);
        let declared_slots = DeclaredParams::new(self.ctx, &declared_slots);
        let mut slots: Vec<ParamKey> = (declared_slots.params().iter())
            .map(|slot| match slot.decl {
                DeclExtra::Type { .. } => Some(self.shape(self.type_parameter(slot)?)),
                DeclExtra::Value { .. } => Some(self.param_read(slot)),
                DeclExtra::Origin { .. } => None,
            })
            .collect::<Option<_>>()?;
        if !self.enclosing_type_params.is_empty() {
            slots.insert(0, self.shape(self.type_handle(&self_ty).ok()?));
        }
        let spelling = apply(self.ctx, &symbol, slots, self.folded_kind(&constructed)?);
        let mut stored: Vec<Option<ParamKey>> = vec![None; declared.len()];
        for statement in declaration.body {
            let so_far: Vec<_> = declared
                .iter()
                .zip(&stored)
                .filter_map(|((name, _), value)| {
                    let (name, value) = (name.clone(), (*value)?);
                    Some(PayloadField { name, value })
                })
                .collect();
            let this = struct_value(self.ctx, &so_far, spelling);
            self.local_comptime_parameters
                .last_mut()?
                .insert("self".to_string(), (level, this));
            if let StmtKind::Assign { name, value, .. } = &statement.kind
                && name == "self"
            {
                let whole = self.builtin_value(value, &constructed)?;
                for ((field, field_ty), slot) in declared.iter().zip(&mut stored) {
                    *slot = Some(self.folded_field(whole, field, field_ty)?);
                }
                continue;
            }
            let StmtKind::SetPlace { place, value } = &statement.kind else {
                self.folded_leading_statement(statement, level)?;
                continue;
            };
            let ExprKind::Member { object, field } = &place.kind else {
                return None;
            };
            if !matches!(&object.kind, ExprKind::Identifier(name) if name == "self") {
                return None;
            }
            let index = declared.iter().position(|(name, _)| name == field)?;
            stored[index] = Some(self.builtin_value(value, &declared[index].1)?);
        }
        declared
            .into_iter()
            .zip(stored)
            .map(|((name, _), value)| Some((name, value?.into())))
            .collect()
    }

    /// Bind or drop `statement`, one a builtin body may hold before its
    /// result: a docstring or `pass`, a `var` or `comptime` binding bound at
    /// `level`, or a `comptime assert` or a call of a builtin function with
    /// no result (`_simd_construction_checks[Self.dtype, Self.length]()`),
    /// which the pin's fold drops (a closed assert is the body check's to
    /// judge). `None` for any other statement.
    fn folded_leading_statement(&mut self, statement: &Stmt, level: usize) -> Option<()> {
        match &statement.kind {
            StmtKind::Pass
            | StmtKind::Expr(Expr {
                kind: ExprKind::Str(_),
                ..
            })
            | StmtKind::ComptimeAssert { .. } => Some(()),
            StmtKind::Expr(Expr {
                kind: ExprKind::Call { name, .. },
                ..
            }) if self.builtin_procedures.contains(name)
                && self.binding_scope(name).is_none_or(|scope| scope == 0) =>
            {
                Some(())
            }
            StmtKind::VarDecl { name, value, .. }
            | StmtKind::Comptime {
                name,
                value,
                type_params: _,
                ty: _,
                where_clauses: _,
            } => {
                let bound = self.builtin_operand(value)?;
                self.local_comptime_parameters
                    .last_mut()?
                    .insert(name.clone(), (level, bound));
                Some(())
            }
            _ => None,
        }
    }

    /// The parameter expression of a builtin body's value of type `ty`, a
    /// closed one materialized at it. A closed value of type `!kgen.simd`
    /// is the `SIMD` value whose storage it is, as the parameter domain
    /// holds a vector's storage, and a symbolic one is typed at the
    /// storage. A symbolic value of another type converts through `ty`'s
    /// `@implicit` initializer, as the returned `pop.simd.and` storage of
    /// `Bool.__and__` becomes its `Bool`; a conversion whose initializer
    /// has not folded yet folds nothing, and the body waits for it.
    fn builtin_value(&self, value: &Expr, ty: &Ty) -> Option<ParamKey> {
        let ctx = self.ctx;
        let vector = self.type_handle(&mojito_types::types::storage_value_ty(ty));
        let value = self.builtin_operand(value)?;
        let value = match self.constant(value) {
            Some(closed) => {
                let closed = materialized(ctx, closed, vector.ok()?.0)?;
                typed_constant(ctx, closed, self.folded_kind(ty)?).ok()?
            }
            None if !self.is_folded_value_of(value, ty) => {
                let (found, declared) = (self.value_type(value)?, self.type_handle(ty).ok()?);
                let argument = self.seam.param(value).ok()?;
                let converted = self
                    .implicit_parameter_application(found, declared, |_| Some(argument))
                    .ok()
                    .flatten();
                self.applied_key(converted).filter(|converted| {
                    !matches!(converted.get(ctx).node, PayloadNode::Apply { .. })
                })?
            }
            None => value,
        };
        self.is_folded_value_of(value, ty).then_some(value)
    }

    /// Whether `value` is a compile-time value of the type `ty`.
    fn is_folded_value_of(&self, value: ParamKey, ty: &Ty) -> bool {
        (self.folded_kind(ty)).is_some_and(|ty| same_type(self.ctx, value.get(self.ctx).ty, ty))
    }

    /// The parameter expression of a builtin body's operand, built as a
    /// type argument is.
    fn builtin_operand(&self, expr: &Expr) -> Option<ParamKey> {
        let _lifting = self.lifting_position();
        self.compile_dependent_ct_expr(expr)
            .ok()
            .filter(|built| self.value_type(*built).is_some())
    }
}

/// The operator expression ``__mlir_op.`op`(a, b)`` computes when `op` is a
/// `pop` or `index` op the compile-time builder reads, an infix operator or
/// a negation over the same operands (`a + b` for `pop.add`, `a < b` for
/// `index.cmp` at `slt`), as upstream's parameter folder reads the op.
/// `pop.select` over `c.__mlir_bool__()` is the conditional `a if c else
/// b`. A builtin cast is its sugar: `pop.cast_to_builtin` over `s` is
/// `s.__mlir_index__()` and `pop.cast_from_builtin` over `i` is
/// `Int(mlir_value=i)._mlir_value`, the result type its `_type=` names being the one
/// the check gave the op; at the `bool` pair they are
/// `Bool(mlir_value=s).__mlir_i1__()` and `Bool(value=i)._mlir_value`.
/// `None` for any other expression or op.
pub(super) fn mlir_op_operator(expr: &Expr) -> Option<Expr> {
    let (callee, param_args, args, kwargs) = match &expr.kind {
        ExprKind::MethodCall {
            object,
            method,
            args,
            kwargs,
        } => ((&**object, method.as_str()), [].as_slice(), args, kwargs),
        ExprKind::Invoke {
            callee,
            param_args,
            args,
            kwargs,
        } => match &callee.kind {
            ExprKind::Member { object, field } => (
                (&**object, field.as_str()),
                param_args.as_slice(),
                args,
                kwargs,
            ),
            _ => return None,
        },
        _ => return None,
    };
    let (object, name) = callee;
    if !matches!(&object.kind, ExprKind::Identifier(op) if op == "__mlir_op") || !kwargs.is_empty()
    {
        return None;
    }
    let mut predicate = None;
    let mut typed = false;
    let mut boolean = false;
    for argument in param_args {
        match argument {
            mojito_ast::ast::ParamArg::Named { name, value } if name == "pred" => {
                predicate = Some(super::method_calls::mlir_attribute(value)?);
            }
            // The `ui8` pair has no operator sugar: [`dtype_code_op`]
            // reads it.
            mojito_ast::ast::ParamArg::Named { name, value }
                if name == "_type" && names_builtin_pair(value, &["ui8", "!kgen.scalar<ui8>"]) =>
            {
                return None;
            }
            mojito_ast::ast::ParamArg::Named { name, value } if name == "_type" => {
                typed = true;
                boolean = names_builtin_pair(value, &["i1", "!kgen.scalar<bool>"]);
            }
            _ => return None,
        }
    }
    let at_call = |kind: ExprKind| {
        let mut call = Expr::new(kind, expr.span);
        call.source.clone_from(&expr.source);
        call
    };
    let method_call = |object: Expr, method: &str| ExprKind::MethodCall {
        object: Box::new(object),
        method: method.to_string(),
        args: Vec::new(),
        kwargs: Vec::new(),
    };
    let storage_call = |name: &str, value: &Expr| ExprKind::Call {
        name: name.to_string(),
        param_args: Vec::new(),
        args: Vec::new(),
        kwargs: vec![mojito_ast::ast::KwArg {
            name: "mlir_value".to_string(),
            value: value.clone(),
        }],
    };
    let op = MlirOp::parse(name, predicate).ok()?;
    let kind = match (op.lowering(), args.as_slice()) {
        (MlirLowering::BuiltinCast, [operand]) if boolean && op == MlirOp::PopCastToBuiltin => {
            method_call(
                at_call(storage_call(ScalarKind::Bool.name(), operand)),
                "__mlir_i1__",
            )
        }
        (MlirLowering::BuiltinCast, [operand]) if boolean => ExprKind::Member {
            object: Box::new(at_call(ExprKind::Call {
                name: ScalarKind::Bool.name().to_string(),
                param_args: Vec::new(),
                args: Vec::new(),
                kwargs: vec![mojito_ast::ast::KwArg {
                    name: "value".to_string(),
                    value: operand.clone(),
                }],
            })),
            field: mojito_types::ct::MLIR_VALUE_FIELD.to_string(),
        },
        (MlirLowering::BuiltinCast, [operand]) if typed && op == MlirOp::PopCastToBuiltin => {
            method_call(operand.clone(), "__mlir_index__")
        }
        (MlirLowering::BuiltinCast, [operand]) if typed => ExprKind::Member {
            object: Box::new(at_call(storage_call(ScalarKind::Int.name(), operand))),
            field: mojito_types::ct::MLIR_VALUE_FIELD.to_string(),
        },
        _ if typed => return None,
        // `pop.cmp` is elementwise, where an infix comparison is the
        // reducing dunder: [`mask_op`] reads it.
        _ if matches!(op, MlirOp::PopCmp(_)) => return None,
        (MlirLowering::Binary(op), [left, right]) => {
            ExprKind::Infix(op, Box::new(left.clone()), Box::new(right.clone()))
        }
        (MlirLowering::Negate, [operand]) => {
            ExprKind::Prefix(PrefixOp::Neg, Box::new(operand.clone()))
        }
        (MlirLowering::Select, [condition, on_true, on_false]) => match &condition.kind {
            ExprKind::MethodCall {
                object,
                method,
                args,
                kwargs,
            } if method == "__mlir_bool__" && args.is_empty() && kwargs.is_empty() => {
                ExprKind::IfExpr {
                    cond: object.clone(),
                    then_branch: Box::new(on_true.clone()),
                    else_branch: Box::new(on_false.clone()),
                }
            }
            _ => return None,
        },
        _ => return None,
    };
    let mut operator = Expr::new(kind, expr.span);
    operator.source.clone_from(&expr.source);
    Some(operator)
}

/// The op and operands of ``__mlir_op.`pop.cmp`[pred=p](a, b)`` or
/// ``__mlir_op.`pop.simd.reduce_and`(m)`` (or `reduce_or`), the lane
/// compares and mask reductions `SIMD`'s comparison bodies fold over, as
/// `ParamContext::simd_cmp` and `simd_reduce`. `None` for any other
/// expression.
pub(super) fn mask_op(expr: &Expr) -> Option<(MlirOp, &[Expr])> {
    let (object, name, param_args, args) = match &expr.kind {
        ExprKind::MethodCall {
            object,
            method,
            args,
            kwargs,
        } if kwargs.is_empty() => (&**object, method.as_str(), [].as_slice(), args),
        ExprKind::Invoke {
            callee,
            param_args,
            args,
            kwargs,
        } if kwargs.is_empty() => match &callee.kind {
            ExprKind::Member { object, field } => {
                (&**object, field.as_str(), param_args.as_slice(), args)
            }
            _ => return None,
        },
        _ => return None,
    };
    if !matches!(&object.kind, ExprKind::Identifier(op) if op == "__mlir_op") {
        return None;
    }
    let predicate = match param_args {
        [] => None,
        [mojito_ast::ast::ParamArg::Named { name, value }] if name == "pred" => {
            Some(super::method_calls::mlir_attribute(value)?)
        }
        _ => return None,
    };
    let op = MlirOp::parse(name, predicate).ok()?;
    match (op, args.as_slice()) {
        (MlirOp::PopCmp(_), [_, _]) | (MlirOp::PopSimdReduceAnd | MlirOp::PopSimdReduceOr, [_]) => {
            Some((op, args))
        }
        _ => None,
    }
}

/// The op, `_type=` attribute, and operand of ``__mlir_op.`pop.simd.splat`[_type=T](x)``
/// or ``__mlir_op.`pop.cast`[_type=T](x)``, the typed ops a builtin
/// `SIMD` initializer folds over, as `ParamOp::SimdSplat` and
/// `ParamOp::Cast`. `None` for any other expression.
pub(super) fn typed_lane_op(expr: &Expr) -> Option<(ParamOp, &mojito_ast::ast::ParamArg, &Expr)> {
    let (name, ty, operand) = typed_mlir_op(expr)?;
    let op = match name {
        "pop.simd.splat" => ParamOp::SimdSplat,
        "pop.cast" => ParamOp::Cast,
        _ => return None,
    };
    Some((op, ty, operand))
}

/// The `_type=` attribute and operand of ``__mlir_op.`kgen.rebind`[_type=T](x)``,
/// the body of upstream's by-value `rebind`, as `ParamOp::Rebind`. `None`
/// for any other expression.
pub(super) fn kgen_rebind_op(expr: &Expr) -> Option<(&mojito_ast::ast::ParamArg, &Expr)> {
    typed_mlir_op(expr)
        .filter(|(name, ..)| *name == "kgen.rebind")
        .map(|(_, ty, operand)| (ty, operand))
}

/// The op and operand of ``__mlir_op.`pop.dtype.to_ui8`(d)``,
/// ``__mlir_op.`pop.dtype.from_ui8`(c)``, or a builtin cast between the
/// MLIR `ui8` and its `!kgen.scalar<ui8>` storage, the ops `DType`'s
/// builtin bodies read its code through (`_as_ui8`, `_from_ui8`), as
/// `ParamOp::{DtypeToUi8, DtypeFromUi8, CastToBuiltin, CastFromBuiltin}`.
/// `None` for any other expression.
pub(super) fn dtype_code_op(expr: &Expr) -> Option<(ParamOp, &Expr)> {
    let (object, name, param_args, args) = match &expr.kind {
        ExprKind::MethodCall {
            object,
            method,
            args,
            kwargs,
        } if kwargs.is_empty() => (&**object, method.as_str(), [].as_slice(), args),
        ExprKind::Invoke {
            callee,
            param_args,
            args,
            kwargs,
        } if kwargs.is_empty() => match &callee.kind {
            ExprKind::Member { object, field } => {
                (&**object, field.as_str(), param_args.as_slice(), args)
            }
            _ => return None,
        },
        _ => return None,
    };
    if !matches!(&object.kind, ExprKind::Identifier(op) if op == "__mlir_op") {
        return None;
    }
    let [operand] = args.as_slice() else {
        return None;
    };
    let op = MlirOp::parse(name, None).ok()?;
    let ui8_cast = |storage: bool| match param_args {
        [mojito_ast::ast::ParamArg::Named { name, value }] if name == "_type" => {
            names_builtin_pair(value, &[if storage { "!kgen.scalar<ui8>" } else { "ui8" }])
        }
        _ => false,
    };
    let op = match (op.lowering(), op) {
        (MlirLowering::Pop(PopOp::DtypeToUi8), _) if param_args.is_empty() => ParamOp::DtypeToUi8,
        (MlirLowering::Pop(PopOp::DtypeFromUi8), _) if param_args.is_empty() => {
            ParamOp::DtypeFromUi8
        }
        (MlirLowering::BuiltinCast, MlirOp::PopCastToBuiltin) if ui8_cast(false) => {
            ParamOp::CastToBuiltin
        }
        (MlirLowering::BuiltinCast, MlirOp::PopCastFromBuiltin) if ui8_cast(true) => {
            ParamOp::CastFromBuiltin
        }
        _ => return None,
    };
    Some((op, operand))
}

/// Whether a builtin cast's `_type=` names one side of `pair`, the MLIR
/// spellings of a builtin and its storage (`i1` and `!kgen.scalar<bool>`).
fn names_builtin_pair(argument: &mojito_ast::ast::ParamArg, pair: &[&str]) -> bool {
    let named = |name: &str| pair.contains(&name);
    match argument {
        mojito_ast::ast::ParamArg::Value(Expr {
            kind: ExprKind::Member { object, field },
            ..
        }) => {
            matches!(&object.kind, ExprKind::Identifier(base) if base == "__mlir_type")
                && named(field)
        }
        _ => false,
    }
}

/// The module functions `stmts` declare every declaration of which is
/// `@always_inline("builtin")` with no result
/// ([`Checker::builtin_procedures`]).
fn builtin_procedures(stmts: &[Stmt]) -> HashSet<String> {
    let mut procedures: HashMap<&str, bool> = HashMap::new();
    for statement in stmts {
        if let StmtKind::Def {
            name,
            decorators,
            ret,
            ..
        } = &statement.kind
        {
            let procedure =
                ret.is_none() && matches!(InlineLevel::of(decorators), Ok(InlineLevel::Builtin));
            *procedures.entry(name).or_insert(true) &= procedure;
        }
    }
    procedures
        .into_iter()
        .filter(|&(_, procedure)| procedure)
        .map(|(name, _)| name.to_string())
        .collect()
}

/// The names a call of the callable family `name` (`f`, `G.f`,
/// `G.__init__`) spells: its own last segment, and a constructor's struct.
fn folded_spellings(name: &str) -> Vec<String> {
    let mut segments = name.rsplit('.');
    let own = segments.next().unwrap_or(name);
    let owner = segments.next().filter(|_| own == "__init__");
    std::iter::once(own)
        .chain(owner)
        .map(str::to_string)
        .collect()
}

/// The names the calls and operators of `body` spell
/// ([`folded_spellings`]): a function's, a method's, and an operator's
/// dunders.
fn call_spellings(body: &[Stmt]) -> Vec<String> {
    #[derive(Default)]
    struct Spellings(Vec<String>);
    impl mojito_ast::visit::Visitor for Spellings {
        fn visit_expr(&mut self, expr: &Expr) {
            match &expr.kind {
                ExprKind::Call { name, .. } => self.0.push(name.clone()),
                ExprKind::MethodCall { method, .. } => self.0.push(method.clone()),
                ExprKind::Invoke { callee, .. } => {
                    if let ExprKind::Member { field, .. } = &callee.kind {
                        self.0.push(field.clone());
                    }
                }
                ExprKind::Infix(op, ..) => self.0.extend(
                    op.dunder()
                        .into_iter()
                        .chain(op.right_operand_dunder())
                        .map(str::to_string),
                ),
                _ => {}
            }
        }
    }
    let mut spellings = Spellings::default();
    mojito_ast::visit::walk_block(&mut spellings, body);
    spellings.0
}

/// A rejection of a builtin body, in the pin's words.
fn builtin_rejection(reason: &str) -> TypeError {
    TypeError::InvalidDecorator(format!("'@always_inline(\"builtin\")' {reason}"))
}

/// The pin's rejection of a call of a callable that is not builtin.
fn non_builtin_call() -> TypeError {
    builtin_rejection("only supports calls to other '@always_inline(\"builtin\")' functions")
}

/// The pin's rejection of a `return` before a builtin body's last
/// statement.
fn early_return() -> TypeError {
    builtin_rejection("does not support MLIR operation lit.return")
}

/// The type of an argument slot ([`ApplicableFunction::argument_slots`])
/// holding a value; `None` for a type slot.
///
/// [`ApplicableFunction::argument_slots`]: comptime_validation::ApplicableFunction::argument_slots
const fn slot_ty(slot: &DeclaredParam<'_>) -> Option<AstType> {
    match slot.decl {
        DeclExtra::Value { .. } => Some(AstType(slot.input)),
        DeclExtra::Type { .. } | DeclExtra::Origin { .. } => None,
    }
}

/// Whether `body` holds a `return` anywhere.
fn returns(body: &[Stmt]) -> bool {
    struct Returns(bool);
    impl mojito_ast::visit::Visitor for Returns {
        fn visit_stmt(&mut self, statement: &Stmt) {
            self.0 |= matches!(statement.kind, StmtKind::Return(_));
        }
    }
    let mut found = Returns(false);
    mojito_ast::visit::walk_block(&mut found, body);
    found.0
}

/// Whether `body` applies any callable of `symbols`.
fn applies_any(ctx: &Context, body: &FoldedBody, symbols: &HashSet<String>) -> bool {
    fn applies(ctx: &Context, value: ParamKey, symbols: &HashSet<String>) -> bool {
        let node = &value.get(ctx).node;
        matches!(node, PayloadNode::Apply { function, .. } if symbols.contains(function))
            || (node.operands().into_iter()).any(|operand| applies(ctx, operand, symbols))
    }
    match body {
        FoldedBody::Value(value) => applies(ctx, value.key(), symbols),
        FoldedBody::Fields(fields) => {
            (fields.iter()).any(|(_, value)| applies(ctx, value.key(), symbols))
        }
    }
}

/// The op name, `_type=` attribute, and operand of a typed one-operand
/// ``__mlir_op.`name`[_type=T](x)``. `None` for any other expression.
fn typed_mlir_op(expr: &Expr) -> Option<(&str, &mojito_ast::ast::ParamArg, &Expr)> {
    let ExprKind::Invoke {
        callee,
        param_args,
        args,
        kwargs,
    } = &expr.kind
    else {
        return None;
    };
    let ExprKind::Member { object, field } = &callee.kind else {
        return None;
    };
    match (&object.kind, param_args.as_slice(), args.as_slice()) {
        (
            ExprKind::Identifier(base),
            [mojito_ast::ast::ParamArg::Named { name, value }],
            [operand],
        ) if base == "__mlir_op" && name == "_type" && kwargs.is_empty() => {
            Some((field.as_str(), value.as_ref(), operand))
        }
        _ => None,
    }
}
