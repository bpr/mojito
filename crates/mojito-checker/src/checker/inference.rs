//! Expression type inference core: the `infer`/`infer_impl` dispatch, reference-
//! and storage-value inference, comprehension and named-binding checking, and
//! list/tuple/variant construction inference. Extracted from `checker.rs`;
//! see `docs/symbol-map.md`.

use super::comptime_validation::ComptimeTest;
use super::traits::RegisterPassability;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::types::{DeferredType, FuncType};
use mojito_dialect::lit::signature::PayloadEnvironment;

/// The `$contextual` sentinel root's span, when `expression` is a leading-dot
/// member chain (`.red`, `.make(1).brighten()`, `.a.b[i]`).
pub(super) fn contextual_root_span(expression: &Expr) -> Option<mojito_common::token::SourceSpan> {
    mojito_ast::ast::contextual_root(expression).map(Expr::source_span)
}

impl Checker<'_> {
    /// The base type a leading-dot value of a compile-time parameter declared
    /// as `ty` roots at (`f[.bool]()`, `[d: DType = .int64]`): the parameter's
    /// declared type, as upstream resolves it.
    pub(super) fn contextual_parameter_base(
        &self,
        ty: AstType,
        expr: &Expr,
    ) -> Result<String, TypeError> {
        ty.non_pointer_struct(self.ctx)
            .filter(|applied| applied.args.is_empty())
            .map(|applied| applied.symbol.clone())
            .ok_or_else(|| TypeError::ContextualMember {
                member: contextual_member_name(expr),
                reason: format!(
                    "the parameter type '{}' does not supply struct members; \
                     write the base type explicitly",
                    ty.display(self.printer())
                ),
            })
    }

    /// Check a comprehension in its own lexical scope and cache its result type
    /// for ordinary read-only expression inference. Clauses are visited in
    /// source order, so a later iterable/filter sees earlier bindings while the
    /// produced key/value sees all generator bindings.
    pub(super) fn check_comprehension(&mut self, expression: &Expr) -> Result<(), TypeError> {
        let ExprKind::Comprehension {
            kind,
            key,
            value,
            clauses,
        } = &expression.kind
        else {
            return Ok(());
        };

        let scope_base = self.scopes.len();
        let mut bindings = Vec::new();
        let mut iterables = Vec::new();
        self.raise_observation_frames
            .borrow_mut()
            .push((self.handled_raise_depth, false));
        let result = (|| {
            for clause in clauses {
                match clause {
                    mojito_ast::ast::ComprehensionClause::For { target, iter, .. } => {
                        let hidden = format!("$for{}", target.syntax_id.0);
                        let (var, binding, unpack) = match target.loop_binding() {
                            Some((name, mode)) => (name, mode, false),
                            None => (
                                hidden.as_str(),
                                mojito_ast::ast::BindingMode::Immutable,
                                true,
                            ),
                        };
                        let binding = &binding;
                        self.register_named_bindings(iter)?;
                        let iter_ty = self.convert_literal_iterable(iter, self.infer(iter)?);
                        let iter_ty = self.held_type(iter_ty)?;
                        let (source, source_mutable) = self.iteration_source(iter);
                        let (protocol, raises) = self.loop_site_protocol(
                            iter,
                            &iter_ty,
                            Self::iteration_mode(iter),
                            *binding,
                            source.as_ref(),
                            source_mutable,
                        )?;
                        if !raises.is_empty() {
                            self.raising_iterations
                                .borrow_mut()
                                .insert(iter.source_span());
                        }
                        for (operation, error) in raises {
                            self.require_error(operation, self.type_handle(&error)?)?;
                        }
                        let binding_plan =
                            protocol.binding.as_deref().cloned().ok_or_else(|| {
                                TypeError::InvariantViolation(
                                    "a loop protocol lost its binding plan".into(),
                                )
                            })?;
                        self.record_at(iter.source_span()).iteration_protocol =
                            Some(Box::new(protocol));
                        let binding_ty = binding_plan.binding_ty.clone();
                        let deinitable = self.is_deinitable(self.asked(&binding_ty));
                        self.record_binding_verdict(iter.source_span(), &binding_ty);
                        // A generator binder scopes everything to its right, but
                        // not its own iterable. Giving every generator a lexical
                        // scope also permits a later generator to shadow the same
                        // spelling without changing an outer local.
                        self.push_scope();
                        self.declare_loop_binder(var, &binding_plan)?;
                        let owner = self.lookup_owner(var).ok_or_else(|| {
                            TypeError::InvariantViolation(format!(
                                "comprehension binder '{var}' has no stable owner"
                            ))
                        })?;
                        iterables.push(iter.source_span());
                        bindings.push(mojito_checked::checked::CheckedComprehensionBinding {
                            name: var.to_string(),
                            owner,
                            ty: self.held_type(self.lookup(var).ok_or_else(|| {
                                TypeError::InvariantViolation(format!(
                                    "comprehension binder '{var}' has no checked type"
                                ))
                            })?)?,
                            plan: binding_plan,
                            deinitable,
                        });
                        if unpack {
                            self.check_loop_target(target, var, None, true)?;
                        }
                    }
                    mojito_ast::ast::ComprehensionClause::If(condition) => {
                        self.register_named_bindings(condition)?;
                        self.expect_bool(condition, "comprehension filter")?;
                        // A filter creates a non-consuming path: an element the
                        // condition skips is dropped without its explicit
                        // destructor, which a linear binder cannot permit.
                        if let Some(linear) = bindings.iter().find(|binding| {
                            !binding.deinitable
                                && matches!(
                                    binding.plan.action,
                                    mojito_checked::checked::IterationBindingAction::MoveValue
                                )
                        }) {
                            let obligation = self.residual_obligation_suffix(&linear.ty);
                            return Err(TypeError::Unsupported(format!(
                                "a comprehension filter would abandon skipped non-Deinitable '{}' elements without explicit destruction{obligation}",
                                linear.ty
                            )));
                        }
                    }
                }
            }

            if let Some(key) = key {
                self.register_named_bindings(key)?;
            }
            self.register_named_bindings(value)?;
            let value_ty = self.recorded_element_ty(value)?;
            self.check_consuming(value, value_ty, "collection comprehension element")?;
            let value_ty = self.held_type(value_ty)?;
            let result_ty = match kind {
                mojito_ast::ast::CollectionKind::List => list_type(value_ty),
                mojito_ast::ast::CollectionKind::Set => self.nominal_set(value_ty),
                mojito_ast::ast::CollectionKind::Dict => {
                    let key = key.as_ref().expect("dictionary comprehension has a key");
                    let key_ty = self.recorded_element_ty(key)?;
                    self.check_consuming(key, key_ty, "dictionary comprehension key")?;
                    self.nominal_dict(self.held_type(key_ty)?, value_ty)
                }
            };
            self.check_declared_application(&result_ty)?;
            self.record_comprehension_construction(
                expression.source_span(),
                self.type_handle(&result_ty)?,
            )?;
            self.record_at(expression.source_span()).ty = Some(result_ty);
            self.record_at(expression.source_span())
                .comprehension_bindings = Some(bindings.clone());
            self.comprehension_iterables
                .borrow_mut()
                .insert(expression.source_span(), iterables.clone());
            Ok(())
        })();
        while self.scopes.len() > scope_base {
            self.pop_scope();
        }
        let raised = self
            .raise_observation_frames
            .borrow_mut()
            .pop()
            .is_some_and(|(_, flag)| flag);
        if result.is_ok()
            && raised
            && let Some(linear) = bindings.iter().find(|binding| {
                !binding.deinitable
                    && matches!(
                        binding.plan.action,
                        mojito_checked::checked::IterationBindingAction::MoveValue
                    )
            })
        {
            // A propagating error aborts the comprehension mid-iteration,
            // abandoning residual elements exactly like a loop's raise.
            let obligation = self.residual_obligation_suffix(&linear.ty);
            return Err(TypeError::Unsupported(format!(
                "a raising call in a comprehension would abandon non-Deinitable '{}' elements without explicit destruction{obligation}",
                linear.ty
            )));
        }
        result
    }

    /// Check a lambda expression's hidden definition through the nested-def
    /// pipeline and cache the finalized function-value type (and binding)
    /// under the expression's span, mirroring the comprehension pattern:
    /// declaration needs `&mut self`, so it runs during statement-root
    /// registration, and `infer_impl` reads the cache.
    pub(super) fn check_lambda(&mut self, expression: &Expr) -> Result<(), TypeError> {
        let ExprKind::Lambda { def } = &expression.kind else {
            return Ok(());
        };
        let span = expression.source_span();
        if self.has_fact(&span, |facts| facts.ty.is_some()) {
            return Ok(());
        }
        self.check_def(def, true)?;
        let ty = self
            .declaration_types
            .borrow()
            .get(&mojito_checked::checked::AnnotationSite::FunctionType {
                module: def.module.clone(),
                declaration: def.span,
                syntax: def.syntax_id,
            })
            .cloned()
            .ok_or_else(|| {
                TypeError::InvariantViolation(
                    "lambda definition lost its finalized function type".to_string(),
                )
            })?;
        if let Some(owner) = self.fact(&def.source_span(), |facts| facts.statement_binding.as_ref())
        {
            self.record_at(span.clone()).binding = Some(owner);
        }
        let ty = match self.nested_callable_symbol(expression) {
            Some(function) => self.with_declared_defaults(&function, &[], ty),
            None => ty,
        };
        self.record_at(span).ty = Some(ty);
        Ok(())
    }

    pub(super) fn register_named_bindings(&mut self, expression: &Expr) -> Result<(), TypeError> {
        if matches!(expression.kind, ExprKind::Comprehension { .. }) {
            return self.check_comprehension(expression);
        }
        if matches!(expression.kind, ExprKind::Lambda { .. }) {
            return self.check_lambda(expression);
        }
        if let ExprKind::Named { target, value } = &expression.kind {
            // A target other than a name is stored as `target = value` is,
            // its subexpressions first; the walrus yields its destination
            // ([`Self::walrus_place`]) at the type the store records. A
            // subscript stored through its `__setitem__` is no memory lvalue:
            // the walrus yields an implicit copy of its right-hand side, as
            // upstream's `emitWalrus` does.
            let ExprKind::Identifier(name) = &target.kind else {
                self.register_named_bindings(target)?;
                self.register_named_bindings(value)?;
                let ty = self.check_set_place(target, value)?;
                if self.walrus_stores_through_setter(expression) && !self.is_implicitly_copyable(ty)
                {
                    return Err(TypeError::ImplicitCopy {
                        ty: ty.display(self.printer()).to_string(),
                        context: "a walrus over a subscript its '__setitem__' stores yields \
                                  its right-hand side"
                            .to_string(),
                        transferable: true,
                        copyable: self.is_copyable(ty),
                    });
                }
                return self.record_walrus(expression, ty);
            };
            self.register_named_bindings(value)?;
            let base = self
                .function_bases
                .last()
                .copied()
                .unwrap_or_else(|| self.scopes.len().saturating_sub(1));
            // A walrus only updates a variable already in scope; it never
            // introduces one, so an unknown target is the same defect as a
            // var-less assignment, and a function's name is no variable.
            let existing = self.scopes[base..]
                .iter()
                .rev()
                .find_map(|scope| scope.get(name))
                .and_then(super::scopes::ScopeValue::ty);
            // The walrus yields its destination, read at the variable's type.
            let destination = self.lookup_referent(name).or(existing);
            let found = match destination {
                Some(assigned) => self.with_result_slot(
                    value,
                    assigned,
                    || self.assigned_places(name),
                    || self.infer_toward(value, Some(assigned)),
                )?,
                None => self.infer(value)?,
            };
            let (Some(existing), Some(destination)) = (existing, destination) else {
                return Err(if self.names_function(name) {
                    TypeError::ImmutableBinding(name.clone())
                } else {
                    TypeError::AssignToUndeclared(name.clone())
                });
            };
            if !self.is_binding_mutable(name) {
                return Err(TypeError::ImmutableBinding(name.clone()));
            }
            if !self.value_coerces(found, existing) {
                return Err(TypeError::TypeMismatch {
                    expected: existing.display(self.printer()).to_string(),
                    found: found.display(self.printer()).to_string(),
                    context: format!("walrus assignment to '{name}'"),
                });
            }
            self.record_walrus(expression, destination)?;
            return Ok(());
        }
        match &expression.kind {
            ExprKind::Prefix(_, value) | ExprKind::Transfer(value) => {
                self.register_named_bindings(value)?;
            }
            ExprKind::Infix(_, left, right)
            | ExprKind::Index {
                object: left,
                index: right,
            } => {
                self.register_named_bindings(left)?;
                self.register_named_bindings(right)?;
            }
            ExprKind::Call {
                param_args,
                args,
                kwargs,
                ..
            } => {
                // A lambda bound to a compile-time parameter is checked
                // where it stands, so its parameter binding can judge it.
                for argument in param_args {
                    if let Some(lambda) = parameter_lambda(argument) {
                        self.register_named_bindings(lambda)?;
                    }
                }
                for argument in args {
                    self.register_named_bindings(argument)?;
                }
                for argument in kwargs {
                    self.register_named_bindings(&argument.value)?;
                }
            }
            ExprKind::InitializerList { args, kwargs } => {
                for argument in args {
                    self.register_named_bindings(argument)?;
                }
                for argument in kwargs {
                    self.register_named_bindings(&argument.value)?;
                }
            }
            ExprKind::Invoke {
                callee,
                args,
                kwargs,
                ..
            } => {
                self.register_named_bindings(callee)?;
                for argument in args {
                    self.register_named_bindings(argument)?;
                }
                for argument in kwargs {
                    self.register_named_bindings(&argument.value)?;
                }
            }
            ExprKind::Member { object, .. } => self.register_named_bindings(object)?,
            ExprKind::MethodCall {
                object,
                args,
                kwargs,
                ..
            } => {
                self.register_named_bindings(object)?;
                for argument in args {
                    self.register_named_bindings(argument)?;
                }
                for argument in kwargs {
                    self.register_named_bindings(&argument.value)?;
                }
            }
            ExprKind::SliceLiteral { lower, upper, step } => {
                for bound in [lower, upper, step].into_iter().flatten() {
                    self.register_named_bindings(bound)?;
                }
            }
            ExprKind::MultiIndex { object, args } => {
                self.register_named_bindings(object)?;
                for argument in args {
                    self.register_named_bindings(argument.value())?;
                }
            }
            ExprKind::ListLit(values) | ExprKind::TupleLit(values) => {
                for value in values {
                    self.register_named_bindings(value)?;
                }
            }
            ExprKind::BraceLit(entries) => {
                for (key, value) in entries {
                    self.register_named_bindings(key)?;
                    if let Some(value) = value {
                        self.register_named_bindings(value)?;
                    }
                }
            }
            ExprKind::IfExpr {
                cond,
                then_branch,
                else_branch,
            } => {
                self.register_named_bindings(cond)?;
                self.register_named_bindings(then_branch)?;
                self.register_named_bindings(else_branch)?;
            }
            ExprKind::Compare { first, rest } => {
                self.register_named_bindings(first)?;
                for (_, value) in rest {
                    self.register_named_bindings(value)?;
                }
            }
            ExprKind::TString { parts, .. } => {
                for part in parts {
                    if let TStringPart::Expr(value) = part {
                        self.register_named_bindings(value)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// `expr`'s type. A field projection types its object once, and a call
    /// its arguments, as a method call types its receiver and arguments
    /// ([`Self::with_argument_memo`]) and upstream's parser emits each
    /// operand once: a projection's member read, place type, and reference
    /// handle each ask for the object's type, and a generic call's solving
    /// and binding each ask for an argument's, so a chain `a.x.x…x` or a
    /// nest `wrap(wrap(…))` would otherwise retype its innermost operand a
    /// number of times exponential in its depth.
    pub(super) fn infer(&self, expr: &Expr) -> Result<AstType, TypeError> {
        let infer = || self.memoized_infer(expr, || self.infer_unmemoized(expr));
        if matches!(
            expr.kind,
            ExprKind::Member { .. }
                | ExprKind::Call { .. }
                | ExprKind::TupleLit(_)
                | ExprKind::ListLit(_)
        ) {
            self.with_argument_memo(infer)
        } else {
            infer()
        }
    }

    fn infer_unmemoized(&self, expr: &Expr) -> Result<AstType, TypeError> {
        // A slice literal types its operands; its own type is its
        // parameter's, which binding it records
        // (`bind_selected_slice_literals`), else its default type.
        if let ExprKind::SliceLiteral { lower, upper, step } = &expr.kind {
            for operand in [lower, upper, step].into_iter().flatten() {
                self.infer(operand)?;
            }
            return self.slice_literal_type(expr).ok_or_else(|| {
                TypeError::InvariantViolation("a slice literal has no default type".to_string())
            });
        }
        if let Some(ty) = self.synthetic_store_value_ty(expr) {
            return Ok(ty);
        }
        // A leading-dot member chain is only meaningful where an expected
        // type flows; plain inference has no context to resolve it.
        if contextual_root_span(expr).is_some() {
            let member = contextual_member_name(expr);
            return Err(TypeError::ContextualMember {
                reason: format!(
                    "no contextual type is available here; write 'SomeType.{member}' or add a type annotation"
                ),
                member,
            });
        }
        let found = self
            .infer_impl(expr)
            .map(|ty| match expr.kind {
                ExprKind::Identifier(_)
                | ExprKind::Member { .. }
                | ExprKind::MethodCall { .. }
                | ExprKind::Call { .. }
                | ExprKind::Invoke { .. }
                | ExprKind::Index { .. } => self.use_ty(expr, ty),
                _ => ty,
            })
            .and_then(|ty| match expr.kind {
                ExprKind::MethodCall { .. } | ExprKind::Invoke { .. } => {
                    self.settle_implicit_origin_of(self.settle_symbolic_cast_pointer(ty))
                }
                ExprKind::Call { .. } => self.settle_implicit_origin_of(ty),
                _ => Ok(ty),
            })
            .and_then(|ty| self.reject_runtime_deferred_call(expr, ty))?;
        // A struct read as a value is its metatype, which no run-time
        // position holds: a probe that types a type operand as an
        // expression records nothing, and a discard records its own
        // ([`Self::record_discarded_metatype`]).
        if found.metatype_instance(self.ctx).is_none() {
            // A conditional's arms carry their own conversions.
            if found.is_scalar_simd(self.ctx)
                && !matches!(expr.kind, ExprKind::IfExpr { .. })
                && let Some(literal_ty) = self
                    .exact_literal_value(expr)
                    .as_ref()
                    .and_then(|value| AstType::of_literal_value(self.ctx, value))
            {
                self.record_literal_materializations(expr, literal_ty, found)?;
            }
            self.record_folded_builtin_call(expr);
            let ty = self.held_type(found)?;
            self.record_at(expr.source_span()).ty = Some(ty.clone());
            self.record_linear_temporary(expr, found);
            self.materialize_parameter_read(expr, found);
            if let Some(reference) = self
                .emitter
                .borrow()
                .get(&expr.source_span())
                .and_then(|facts| facts.reference_result.as_ref())
                && self.is_implicitly_copyable(self.asked(&reference.referent))
            {
                self.copyable_reference_result_reads
                    .borrow_mut()
                    .insert(expr.source_span());
            }
            let place_ty = match &expr.kind {
                ExprKind::Identifier(_) | ExprKind::Member { .. } => self
                    .place_storage_ty(expr)
                    .map(|ty| self.held_type(ty))
                    .transpose()?,
                _ if expr.bracket_application().is_some() && self.is_variant_projection(expr) => {
                    Some(ty)
                }
                ExprKind::Index { index, .. } if index.is_slice_literal() => None,
                ExprKind::Index { object, index } => {
                    Some(match self.index_storage_ty(object, index) {
                        Some(stored) => self.held_type(stored)?,
                        None => ty,
                    })
                }
                _ => None,
            };
            if let Some(place_ty) = place_ty {
                self.record_at(expr.source_span()).place_ty = Some(place_ty);
            }
        }
        Ok(found)
    }

    /// Record the metatype `found` of a struct read as a discarded value
    /// (`_ = Int`, a statement `Int`), which [`Self::infer`] leaves
    /// unrecorded: the discard lowers to nothing.
    pub(super) fn record_discarded_metatype(&self, expr: &Expr, found: AstType) {
        if found.metatype_instance(self.ctx).is_some() {
            self.record_at(expr.source_span()).ty = self.held_type(found).ok();
        }
    }

    /// Type of a reference *handle* in a context that stores or forwards one.
    /// Ordinary expression inference intentionally reads through references.
    pub(super) fn infer_reference_value(&self, expr: &Expr) -> Option<mojito_types::origin::RefTy> {
        if let Some(construction) = self.spelled_construction(expr) {
            return self.infer_reference_value(&construction);
        }
        if let Some(reference) = self
            .emitter
            .borrow()
            .get(&expr.source_span())
            .and_then(|facts| facts.reference_result.clone())
        {
            return Some(reference);
        }
        match &expr.kind {
            // `^` changes ownership of the reference *value*, not what that
            // value refers to.  Named arguments are likewise transparent to
            // contextual reference-value inference.  Ordinary inference still
            // reads through both forms unless the surrounding storage/call
            // context explicitly asks to retain the handle.
            ExprKind::Transfer(inner) | ExprKind::Named { value: inner, .. } => {
                self.infer_reference_value(inner)
            }
            ExprKind::Identifier(name) => self
                .lookup_ref_binding(name)
                .or_else(|| self.lookup_reference_parameter(name)),
            _ if expr.bracket_application().is_some() && self.is_variant_projection(expr) => self
                .fact(&expr.source_span(), |facts| {
                    facts.interior_reference.as_ref()
                })
                .and_then(|origin| {
                    self.infer(expr)
                        .and_then(|referent| self.held_type(referent))
                        .ok()
                        .map(|referent| mojito_types::origin::RefTy {
                            referent,
                            mutability: if self.owner_is_mutable(origin.root) {
                                mojito_types::origin::Mutability::Mutable
                            } else {
                                mojito_types::origin::Mutability::Immutable
                            },
                            origin: mojito_types::origin::Origin::Place(origin),
                            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
                        })
                }),
            ExprKind::Index { index, .. } if index.is_slice_literal() => None,
            ExprKind::Index { object, index } => {
                let referent = self.index_storage_ty(object, index)?;
                self.held_reference(referent).or_else(|| {
                    let origin = self.fact(&expr.source_span(), |facts| {
                        facts.interior_reference.as_ref()
                    })?;
                    Some(mojito_types::origin::RefTy {
                        referent: self.held_type(referent).ok()?,
                        mutability: if self.owner_is_mutable(origin.root) {
                            mojito_types::origin::Mutability::Mutable
                        } else {
                            mojito_types::origin::Mutability::Immutable
                        },
                        origin: mojito_types::origin::Origin::Place(origin),
                        address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
                    })
                })
            }
            _ => None,
        }
    }

    /// Infer the type stored by `expr` when the surrounding context expects a
    /// reference-bearing value. Keeping this contextual and recursive avoids
    /// changing ordinary expression semantics for tuples/lists which merely
    /// contain references.
    pub(super) fn infer_storage_value(
        &self,
        expr: &Expr,
        expected: AstType,
    ) -> Result<AstType, TypeError> {
        match expr.kind {
            // A tuple display is its collector's call at `expected`.
            ExprKind::TupleLit(_) if expected.tuple_elements(self.ctx).is_some() => {
                self.infer_in_context(expr, expected, true)
            }
            // A list display is its literal constructor's call at `expected`.
            ExprKind::ListLit(_)
                if expected.list_element(self.ctx).is_some()
                    || expected.array_parts(self.ctx).is_some() =>
            {
                self.infer_with_expected(expr, expected, true)
            }
            _ if expected.tuple_elements(self.ctx).is_some()
                || expected.list_element(self.ctx).is_some()
                || expected.array_parts(self.ctx).is_some() =>
            {
                self.infer(expr)
            }
            _ => {
                let actual = self.infer(expr)?;
                // A storage element that does not coerce may still convert
                // implicitly (a string literal stored where the nominal
                // String is expected); the recorded constructor wrap makes
                // the element the stored type.
                if !self.storage_value_coerces(actual, expected)
                    && self.record_constructor_conversion(expr, actual, expected)?
                {
                    return Ok(expected);
                }
                Ok(actual)
            }
        }
    }

    /// Whether storage of type `to` takes a value of type `from`
    /// ([`AstType::storage_coerces`]).
    pub(super) fn storage_value_coerces(&self, from: AstType, to: AstType) -> bool {
        from.storage_coerces(self.ctx, to)
    }

    #[allow(clippy::too_many_lines, reason = "TODO: split this pass")]
    pub(super) fn infer_impl(&self, expr: &Expr) -> Result<AstType, TypeError> {
        if let Some(ty) = self.infer_reflection(expr)? {
            return Ok(ty);
        }
        if let Some(ty) = self.infer_type_comparison(expr)? {
            return Ok(ty);
        }
        if let Some(read) = self
            .infer_type_alias_read(expr)
            .or_else(|| self.infer_type_of_read(expr))
        {
            return read;
        }
        match &expr.kind {
            ExprKind::Int(value) => self.type_handle(&Ty::int_literal_of(value)),
            ExprKind::Float(value) => self.type_handle(&Ty::float_literal_of(value)),
            ExprKind::Bool(_) | ExprKind::IsRunInComptimeInterpreter => Ok(AstType::bool(self.ctx)),
            ExprKind::Str(text) => self.type_handle(&Ty::string_literal_of(text)),
            ExprKind::None => Ok(AstType::none(self.ctx)),
            ExprKind::Uninitialized => Err(TypeError::InvariantViolation(
                "uninitialized marker reached expression inference".to_string(),
            )),
            // The marker index of `value[]` is consumed by the pointer subscript
            // paths; reaching ordinary inference means a non-pointer receiver
            // (or a bare use) asked for the dereference spelling.
            ExprKind::EmptySubscript => Err(TypeError::Unsupported(
                "an empty subscript ('value[]') is the pointer dereference; a \
                 non-pointer subscript requires an index argument"
                    .to_string(),
            )),
            // A function type that does not resolve reports why; one that
            // does is a type, which has no run-time value here.
            ExprKind::FunctionType(_) | ExprKind::GeneratorType { .. } => {
                self.type_value(expr)?;
                Err(TypeError::Unsupported(
                    "function types as compile-time values".to_string(),
                ))
            }
            ExprKind::Lambda { .. } => self
                .fact(&expr.source_span(), |facts| facts.ty.as_ref())
                .ok_or_else(|| {
                    TypeError::InvariantViolation(
                        "lambda reached inference before scoped checking".to_string(),
                    )
                })
                .and_then(|ty| self.type_handle(&ty)),
            // The elaborator expands a spread per specialization. A spread
            // of a pack that is still a parameter, among other arguments or
            // into a callee with no symbolic rule, is no verdict on the body.
            ExprKind::Spread(spread) if self.spreads_unbound_pack(spread) => {
                Err(TypeError::SymbolicBoundary(
                    "a call spreading the unbound pack among its arguments".to_string(),
                ))
            }
            ExprKind::Spread(_) => Err(TypeError::Unsupported(
                "call spread outside a specialized type pack".to_string(),
            )),
            // `f[]()`: the empty bracket binds no parameter of the function,
            // and the call binds the rest by inference.
            ExprKind::Invoke {
                callee,
                param_args,
                args,
                kwargs,
            } if param_args.is_empty()
                && let Some((name, param_args)) = self.bracket_callable(callee) =>
            {
                let spelled = super::initializer_list::derived_construction(
                    expr,
                    ExprKind::Call {
                        name,
                        param_args,
                        args: args.clone(),
                        kwargs: kwargs.clone(),
                    },
                );
                self.infer_spelled(expr, spelled)
            }
            ExprKind::Invoke {
                callee,
                param_args,
                args,
                kwargs,
            } => {
                // A `TypeList` proposition over a pack that is still a
                // parameter (`Self.Ts.contains[T]()`) is a `Bool` each
                // instantiation folds.
                if let ExprKind::Member { object, .. } = &callee.kind
                    && let Some(pack) = self.type_pack_named(object)
                    && let Some(proposition) = self.compile_typelist_proposition(expr)?
                {
                    self.record_pack_proposition_value(expr.source_span(), &pack, &proposition)?;
                    return Ok(AstType::bool(self.ctx));
                }
                if let ExprKind::Member { object, field } = &callee.kind
                    && matches!(&object.kind, ExprKind::Identifier(name) if name == "Self")
                    && let Some(element) = self.infer_pack_element_construction(
                        expr.source_span(),
                        field,
                        true,
                        param_args,
                        args,
                        kwargs,
                    )
                {
                    return element;
                }
                if let Some(construction) =
                    self.infer_type_member_construction(expr, callee, param_args, args, kwargs)
                {
                    return construction;
                }
                // Parameterized method syntax is parsed as `Invoke(Member)` so
                // that ordinary indexing remains unambiguous. Keep it a direct
                // method call semantically: bound methods do not become
                // first-class/escaping values merely because their compile-time
                // arguments are explicit. The method dispatch owns the receiver
                // reading: a type-name receiver (`Lanes.ident[Int](3)`) is a
                // static call there and is never inferred as a value.
                if let ExprKind::Member { object, field } = &callee.kind
                    && !self.is_struct_callable_parameter(object, field)
                {
                    match self.infer_method_call(
                        &expr.source_span(),
                        object,
                        field,
                        MethodCallArguments::parameterized(param_args, args, kwargs),
                    ) {
                        Ok(result) => return Ok(result),
                        Err(TypeError::NoSuchMethod { .. }) => {}
                        Err(error) => return Err(error),
                    }
                }
                let callable = self.infer(callee)?;
                if param_args.is_empty()
                    && let Some(typed) =
                        self.infer_call_method(expr, (**callee).clone(), callable, args, kwargs)
                {
                    return typed;
                }
                if let Some(typed) = self
                    .infer_element_call_method(
                        expr,
                        (**callee).clone(),
                        callable,
                        param_args,
                        args,
                        kwargs,
                    )
                    .or_else(|| {
                        self.infer_bracketed_call_method(
                            expr,
                            (**callee).clone(),
                            callable,
                            param_args,
                            args,
                            kwargs,
                        )
                    })
                {
                    return typed;
                }
                // Invoking a callable reached through a reference result
                // (`(objs[0])(3)`) borrows the referent for its `__call__`
                // receiver; it never reads the callable out as an owned value.
                if self.infer_reference_value(callee).is_some() {
                    self.borrowed_reference_receivers
                        .borrow_mut()
                        .insert(callee.source_span());
                }
                // `a.b[i](x)`: value brackets over an indexable runtime member
                // are a subscript of the member value, not parameter
                // application on a callable — the member-base mirror of the
                // identifier-base re-dispatch in `infer_call`.
                let applied = callable.non_pointer_struct(self.ctx);
                if let Some(applied) = &applied
                    && !param_args.is_empty()
                    && param_args
                        .iter()
                        .all(|argument| matches!(argument, mojito_ast::ast::ParamArg::Value(_)))
                    && self.declared_callable_contract(callable).is_none()
                    && self
                        .structs
                        .get(applied.symbol.as_str())
                        .is_some_and(|info| info.methods.contains_key("__getitem__"))
                {
                    let indices: Vec<Expr> = param_args
                        .iter()
                        .filter_map(|argument| match argument {
                            mojito_ast::ast::ParamArg::Value(value) => Some(value.clone()),
                            mojito_ast::ast::ParamArg::Named { .. } => None,
                        })
                        .collect();
                    return self.infer_element_call(
                        expr,
                        (**callee).clone(),
                        indices,
                        args,
                        kwargs,
                    );
                }
                self.reject_trait_callable_call(callable)?;
                let target = self.indirect_callable_target(callable);
                self.record_callable_defaults(&expr.source_span(), callable)?;
                let (ret, _, error, _, _, attributes, _) = self.infer_callable_ty(
                    &expr.source_span(),
                    &callee_label(callee),
                    callable,
                    (param_args, None),
                    args,
                    kwargs,
                )?;
                self.record_declared_attributes(expr.source_span(), &attributes);
                let attributes = attributes.source_order();
                // Replay a callable struct's `Struct.__call__` entry with
                // the callee expression as the receiver actual.
                if let Some(applied) = applied {
                    let method_key = format!("{}.__call__", applied.symbol);
                    let effect_key = target.as_deref().unwrap_or(&method_key);
                    self.apply_transfer_effects(
                        effect_key,
                        Some(callee),
                        args,
                        &expr.source_span(),
                        &SolvedTypes::default(),
                    )?;
                }
                self.record_call_environment_effects(
                    expr.source_span(),
                    callable,
                    param_args,
                    &attributes,
                    args,
                    kwargs,
                )?;
                if let Some(target) = target {
                    self.record_at(expr.source_span()).overload_target = Some(target);
                }
                if let Some(error) = error.filter(|ty| !self.is_never(*ty)) {
                    self.require_call_error(
                        expr.source_span(),
                        "call through a raising callable",
                        error,
                    )?;
                }
                Ok(ret)
            }
            ExprKind::InitializerList { .. } => Err(TypeError::Unsupported(
                "cannot emit initializer list without a contextual type".to_string(),
            )),
            ExprKind::BraceLit(entries) => {
                if entries.is_empty() {
                    return Err(TypeError::Unsupported(
                        "cannot emit initializer list without a contextual type".to_string(),
                    ));
                }
                let dictionary = entries[0].1.is_some();
                if entries
                    .iter()
                    .any(|(_, value)| value.is_some() != dictionary)
                {
                    return Err(TypeError::Unsupported(
                        "set elements and dictionary key/value pairs cannot be mixed".to_string(),
                    ));
                }
                if dictionary {
                    let result = self.nominal_dict(Ty::infer(), Ty::infer());
                    let instance = self.type_handle(&result)?;
                    let construction =
                        self.display_construction(expr, instance).ok_or_else(|| {
                            TypeError::InvariantViolation(format!(
                                "dictionary display at '{result}' spells no construction"
                            ))
                        })?;
                    return self.infer_initializer_list(expr, construction?, instance, true);
                }
                let keys = entries
                    .iter()
                    .map(|(key, _)| key.clone())
                    .collect::<Vec<_>>();
                let key_ty = self.infer_list_elem(&keys)?;
                super::type_resolution::reject_stored_callable_type(
                    self.ctx,
                    key_ty,
                    "a collection display element",
                )?;
                let result = self.nominal_set(self.held_type(key_ty)?);
                self.check_declared_application(&result)?;
                let instance = self.type_handle(&result)?;
                let construction = self.display_construction(expr, instance).ok_or_else(|| {
                    TypeError::InvariantViolation(format!(
                        "set display at '{result}' spells no construction"
                    ))
                })?;
                self.infer_initializer_list(expr, construction?, instance, true)
            }
            ExprKind::Comprehension { .. } => self
                .fact(&expr.source_span(), |facts| facts.ty.as_ref())
                .ok_or_else(|| {
                    TypeError::InvariantViolation(
                        "comprehension reached inference before scoped checking".to_string(),
                    )
                })
                .and_then(|ty| self.type_handle(&ty)),
            ExprKind::Identifier(name) => {
                self.check_capture_access(name, false)?;
                self.reject_display_crossing(expr)?;
                self.reject_unavailable_reference(name)?;
                self.instantiate_constrained_constant(name)?;
                if let Some(owner) = self.lookup_owner(name) {
                    self.record_at(expr.source_span()).binding = Some(owner);
                }
                if self
                    .lookup_owner(name)
                    .is_some_and(|owner| self.uninitialized.borrow().contains(&owner))
                {
                    return Err(TypeError::Unsupported(format!(
                        "variable '{name}' may be uninitialized"
                    )));
                }
                // A read of a value binder, a module constant, or a local
                // binding of an application is the parameter value its
                // declaration denotes, as upstream's parameter and alias
                // references are. A re-inference of the same value keeps the
                // temporary a borrow of the read already materialized it as,
                // which the borrow's origin names, and the conversion its use
                // already applied to the literal.
                if let Some(value) = self
                    .value_binder_read(name)
                    .or_else(|| self.module_constant_value(name))
                    .or_else(|| self.local_comptime_application(name))
                {
                    let recorded = self.has_fact(&expr.source_span(), |facts| {
                        facts
                            .param_constant()
                            .is_some_and(|(recorded, _)| *recorded == value)
                    });
                    if !recorded {
                        self.record_param_read(expr.source_span(), value, None);
                    }
                }
                // A raw-list parameter (`raw: KGENParamList[T]`) has no
                // runtime form: a compile-time position reads the binder.
                if let Some(ty) = self.lookup(name)
                    && ty.param_list_element(self.ctx).is_some()
                {
                    if self.crosses_to_runtime() {
                        return Err(super::comptime_validation::raw_list_runtime_read(
                            &mojito_types::param_expr::MetaTy::value(self.held_type(ty)?),
                        ));
                    }
                    if let Some(value) = self.value_parameter_in_scope(name) {
                        self.record_param_read(expr.source_span(), value, None);
                    }
                }
                if self.lookup_overloads(name).is_some() {
                    return Err(TypeError::OverloadedReference(name.clone()));
                }
                // A function whose only unbound binders are origins reads as
                // the generator it is, the runtime closure each call through
                // it binds.
                self.lookup(name)
                    .map(|ty| self.lookup_referent(name).unwrap_or(ty))
                    .map_or_else(
                        || match self.raw_list_named(name) {
                            // A compile-time position reads a raw parameter
                            // list as the value it is; it has no runtime form.
                            Some(raw) if !self.crosses_to_runtime() => self
                                .local_comptime_list_type(name)
                                .or_else(|| raw.meta().value_ty().map(|ty| self.asked(&ty)))
                                .ok_or_else(|| TypeError::UndefinedVariable(name.clone())),
                            Some(raw) => Err(super::comptime_validation::raw_list_runtime_read(
                                raw.meta(),
                            )),
                            None => self
                                .infer_type_list_binding_read(expr, name)
                                .or_else(|| self.type_name_metatype(expr, name))
                                .or_else(|| self.signature_binder_read(expr, name))
                                .unwrap_or_else(|| {
                                    // A module `comptime` still to settle is
                                    // demanded where it is read, as upstream
                                    // emits a declaration at its first use.
                                    self.comptime_aliases.contains_key(name);
                                    // The enclosing struct's own parameter is
                                    // spelled `Self.<name>` inside the body.
                                    Err(
                                        if self.is_enclosing_struct_param(name)
                                            && self.lookup_tparam(name).is_none()
                                        {
                                            TypeError::UnqualifiedStructParam(name.clone())
                                        } else {
                                            TypeError::UndefinedVariable(name.clone())
                                        },
                                    )
                                }),
                        },
                        |ty| {
                            if ty.callable(self.ctx).is_none() {
                                return Ok(ty);
                            }
                            let ty = self.held_type(ty)?;
                            self.type_handle(&self.with_named_defaults(name, name, &[], ty))
                        },
                    )
            }
            ExprKind::Prefix(op, operand) => {
                let ty = self.infer_prefix(&expr.source_span(), *op, operand)?;
                self.record_folded_simd_prefix(expr, *op, operand);
                Ok(ty)
            }
            // A `&` composition of traits is a trait read as a value.
            ExprKind::Infix(InfixOp::BitAnd, ..) if let Some(value) = self.trait_value(expr) => {
                value.map(|value| AstType::trait_metatype(self.ctx, value.ty))
            }
            ExprKind::Infix(op, left, right) => {
                let ty = self.infer_infix(Some(expr.source_span()), *op, left, right)?;
                self.record_folded_simd_operator(expr, *op, left, right);
                Ok(ty)
            }
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } => match self
                .infer_unbound_pack_construction(name, param_args, args, kwargs)
                .or_else(|| self.infer_pack_element_call(expr, name, param_args, args, kwargs))
                .or_else(|| self.infer_value_method_call(expr, name, param_args, args, kwargs))
                .or_else(|| self.infer_address_builtin(expr, name, param_args, args, kwargs))
            {
                Some(typed) => typed,
                None => self.infer_call(expr.source_span(), name, param_args, args, kwargs),
            },
            ExprKind::Member { object, field } => {
                self.reject_direct_trait_member(object)?;
                // A field read out of a temporary destroys the rest of it.
                self.record_unconsumed_temporary(object);
                let projected = self.projected_object.replace(Some(object.source_span()));
                let member = self.infer_member(expr.source_span(), object, field);
                *self.projected_object.borrow_mut() = projected;
                // A name no member declares is upstream's attribute
                // fallback, the receiver's `__getattr_param__` call.
                let ty = match member {
                    Err(_)
                        if let Some(spelled) = self.getattr_param_spelling(expr, object, field) =>
                    {
                        return self.infer_spelled(expr, spelled);
                    }
                    member => member?,
                };
                self.reject_field_crossing(expr, ty)?;
                Ok(ty)
            }
            ExprKind::MethodCall {
                object,
                method,
                args,
                kwargs,
            } if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self")
                && !self.binds("Self")
                && let Some(construction) =
                    self.infer_self_alias_construction(expr, method, args, kwargs) =>
            {
                construction
            }
            ExprKind::MethodCall {
                object,
                method,
                args,
                kwargs,
            } if let Some(call) =
                self.infer_struct_callable_parameter_call(expr, object, method, args, kwargs) =>
            {
                call
            }
            ExprKind::MethodCall {
                object,
                method,
                args,
                kwargs,
            } => self
                .infer_initializer_call(expr, (object, method), &[], args, kwargs)
                .unwrap_or_else(|| {
                    self.reject_direct_trait_member(object).and_then(|()| {
                        match self.infer_method_call(
                            &expr.source_span(),
                            object,
                            method,
                            MethodCallArguments::ordinary(args, kwargs),
                        ) {
                            Err(error @ TypeError::NoSuchMethod { .. }) => self
                                .infer_field_call_method(expr, object, method, args, kwargs)
                                .unwrap_or(Err(error)),
                            result => result,
                        }
                    })
                }),
            // Upstream's bracketed attribute (`` __mlir_attr[`8`, ` : index`] ``),
            // unless a binding shadows the name.
            _ if let Some((name, args)) = expr.bracket_application()
                && name == "__mlir_attr"
                && !self.binds(name) =>
            {
                self.read_bracketed_attribute(expr, &args)
            }
            // Upstream's `SubscriptNode` with a slice literal operand: its
            // receiver's `__getitem__` binding the literal.
            ExprKind::Index { object, index } if index.is_slice_literal() => {
                self.infer_slice_subscript(expr, object, index)
            }
            ExprKind::Index { .. } | ExprKind::MultiIndex { .. }
                if let Some(read) = self.read_parametric_value(expr) =>
            {
                read
            }
            // A bracket over a function binds its parameters, as upstream's
            // `SubscriptNode` binds an overload set's.
            ExprKind::Index { .. } | ExprKind::MultiIndex { .. }
                if let Some(applied) = self.infer_bracket_callable(expr) =>
            {
                applied
            }
            // A type application read as a runtime value, in whichever
            // bracket node the parser built it (`pair[1, 2]`, `G[3]`), is
            // its metatype, as a type name is. A struct's bracket is always
            // its parameter binding, so one that fails to bind reports why
            // (`pair[1, 2, 3]` binds one parameter too many).
            ExprKind::Index { .. } | ExprKind::MultiIndex { .. }
                if let Some((name, _)) = expr.bracket_application()
                    && !self.binds(name)
                    && (self.structs.contains_key(name) || self.denotes_type_value(expr)) =>
            {
                self.denoted_type(expr, "a type read as a value")
                    .map(|ty| self.metatype_of(ty.handle()))
            }
            ExprKind::Index { object, index } => {
                // A subscript base that is itself a reference result
                // (`v[List[Int]][0]` on the self-hosted `Variant`) is borrowed
                // for the subscript, like a method receiver, rather than read
                // out as an owned value.
                if matches!(
                    &object.kind,
                    ExprKind::Index { .. } | ExprKind::Invoke { .. }
                ) && self.infer(object).is_ok()
                    && self.infer_reference_value(object).is_some()
                {
                    self.borrowed_reference_receivers
                        .borrow_mut()
                        .insert(object.source_span());
                }
                // A variant projection whose alternative is spelled with a
                // struct name (`v[String]`) arrives as an ordinary index
                // identifier; reinterpret it as the projection's type
                // argument.
                // `v[String]` on a struct declaring a type-keyed
                // `__getitem_param__[T]` (the self-hosted `Variant`): the
                // accessor call, whose reference result is the projected place.
                if let ExprKind::Identifier(vname) = &object.kind
                    && let Some(arg) = self.variant_projection_type_argument(index)
                    && self.type_keyed_accessor_receiver(vname)
                {
                    return self.infer_method_call(
                        &expr.source_span(),
                        object,
                        "__getitem_param__",
                        MethodCallArguments::parameterized(std::slice::from_ref(&arg), &[], &[]),
                    );
                }
                if let Some(arg) = self.variant_projection_type_argument(index)
                    && let Some(variant) = self.variant_projection_receiver(object)?
                    && let Some(alternatives) = variant.variant_alternatives(self.ctx)
                {
                    if let ExprKind::Identifier(vname) = &object.kind {
                        self.check_capture_access(vname, false)?;
                        if let Some(owner) = self.lookup_owner(vname) {
                            self.record_at(expr.source_span()).binding = Some(owner);
                        }
                    }
                    let (index, result) =
                        self.variant_alternative(variant, std::slice::from_ref(&arg))?;
                    self.record_variant_op(
                        expr.source_span(),
                        mojito_checked::checked::VariantOp::Project {
                            alternatives: self.held_types(alternatives)?,
                            index,
                            interior: None,
                        },
                    );
                    self.record_interior_reference(expr.source_span(), expr, "value");
                    // A projection value read copies a Copyable payload out of
                    // the variant's storage rather than aliasing it.
                    if self.is_implicitly_copyable(result) {
                        self.record_at(expr.source_span()).copy_place_value_use = true;
                    }
                    return Ok(result);
                }
                if self.enum_storage_allowed()
                    && let Some(variant) = self.variant_projection_receiver(object)?
                    && let Some(alternatives) = variant.variant_alternatives(self.ctx)
                {
                    return self.infer_enum_payload_projection(expr, alternatives, index);
                }
                self.infer_index(expr.source_span(), object, index)
            }
            // `^` takes its source by one ordered rule
            // ([`Self::transfer_verdict`]), whose verdict lowering applies.
            ExprKind::Transfer(inner) => {
                let ty = self.infer(inner)?;
                let discarded = self
                    .discarded_transfers
                    .borrow()
                    .contains(&expr.source_span());
                let verdict = match self.transfer_verdict(inner, ty) {
                    Err(TypeError::IndirectTransfer) if discarded => {
                        mojito_checked::checked::TransferVerdict::PlaceMove
                    }
                    verdict => verdict?,
                };
                self.record_at(expr.source_span()).transfer_verdict = Some(verdict);
                Ok(ty)
            }
            // An empty list literal needs a contextual element type; the
            // context-aware paths never reach this uncontextualized inference.
            ExprKind::ListLit(elems) if elems.is_empty() => Err(TypeError::CannotInferTypeParam {
                name: LangItem::Array.name().to_string(),
                param: "T".to_string(),
            }),
            // An uncontextualized display merges its elements' types, then is
            // the literal constructor's call at the fixed-size `Array[T, len]`,
            // `Array[T, len](a, b, __list_literal__=None)`, as at the pin.
            ExprKind::ListLit(elems) => {
                let element = self.infer_list_elem(elems)?;
                self.check_callable_display_element(element)?;
                let result = array_type(self.held_type(element)?, elems.len() as i64);
                let instance = self.type_handle(&result)?;
                let construction = self.display_construction(expr, instance).ok_or_else(|| {
                    TypeError::InvariantViolation(format!(
                        "list display at '{result}' spells no construction"
                    ))
                })?;
                self.infer_initializer_list(expr, construction?, instance, true)
            }
            // A tuple display is the call of `Tuple`'s collector, `Tuple(a,
            // b)`, deducing `Ts` from its elements through ordinary overload
            // resolution, as upstream's parser emits it.
            ExprKind::TupleLit(elems) => {
                let construction = super::initializer_list::derived_construction(
                    expr,
                    ExprKind::Call {
                        name: LangItem::Tuple.linked().to_string(),
                        param_args: Vec::new(),
                        args: elems.clone(),
                        kwargs: Vec::new(),
                    },
                );
                self.spelled_instances
                    .borrow_mut()
                    .remove(&construction.source_span());
                self.forget_respelled(&construction);
                let ty = self.infer(&construction)?;
                self.record_spelled_construction(expr, construction, ty)?;
                Ok(ty)
            }
            // A walrus types as the destination or the store
            // `register_named_bindings` checked.
            ExprKind::Named { value, .. } => self
                .fact(&expr.source_span(), |facts| facts.ty.as_ref())
                .map_or_else(|| self.infer(value), |ty| self.type_handle(&ty)),
            // Ternary `a if cond else b`: `cond` must be `Bool`; under a
            // contextual type each arm converts to it when every arm does,
            // else the branches must have a common type (the result type).
            ExprKind::IfExpr {
                cond,
                then_branch,
                else_branch,
            } => self.infer_conditional(expr, cond, then_branch, else_branch),
            // Chained comparison `a < b < c`: each link is a comparison; the
            // result is `Bool`.
            ExprKind::Compare { first, rest } => {
                self.infer_compare_chain(expr.source_span(), first, rest)
            }
            // A slice literal outside a subscript is no expression Mojo
            // spells; the parser builds it only as a bracket operand.
            ExprKind::SliceLiteral { .. } => Err(TypeError::InvariantViolation(
                "a slice literal is typed by its subscript".to_string(),
            )),
            ExprKind::MultiIndex { object, args } => self.infer_multi_subscript(expr, object, args),
            ExprKind::TString { parts, .. } => self.infer_template_string(expr, parts),
        }
    }

    /// The type argument a subscript-shaped Variant projection names: a
    /// struct or scalar type name (`v[String]`), an application that denotes
    /// a type (`v[Box[1]]`), or a substituted type value in a specialized
    /// method body (`self._storage[T]` with `T` baked).
    pub(super) fn variant_projection_type_argument(
        &self,
        index: &Expr,
    ) -> Option<mojito_ast::ast::ParamArg> {
        match &index.kind {
            ExprKind::Identifier(name)
                if self.structs.contains_key(name)
                    || (scalar_type_name(name).is_some() && !self.binds(name))
                    || (self.lookup_tparam(name).is_some() && !self.is_local_binding(name)) =>
            {
                Some(mojito_ast::ast::ParamArg::Value(index.clone()))
            }
            ExprKind::FunctionType(_) | ExprKind::GeneratorType { .. } => {
                self.type_value(index).ok();
                Some(mojito_ast::ast::ParamArg::Value(index.clone()))
            }
            ExprKind::Index { .. } | ExprKind::MultiIndex { .. }
                if self.denoted_type(index, "Variant projection").is_ok() =>
            {
                Some(mojito_ast::ast::ParamArg::Value(index.clone()))
            }
            _ => None,
        }
    }

    /// Whether `object[index]` is a type-keyed projection: a local whose
    /// struct declares `__getitem_param__[T]` subscripted by a type (the
    /// self-hosted `Variant`'s `v[Int]`). Such a subscript is the accessor
    /// call's reference result in value and place positions alike, never a
    /// nominal `__getitem__`/`__setitem__` subscript.
    pub(super) fn type_keyed_projection(&self, object: &Expr, index: &Expr) -> bool {
        matches!(&object.kind, ExprKind::Identifier(name) if self.type_keyed_accessor_receiver(name))
            && self.variant_projection_type_argument(index).is_some()
    }

    /// Whether a variable's struct declares a type-keyed
    /// `__getitem_param__[T]` accessor (the self-hosted `Variant`'s `v[T]`).
    pub(super) fn type_keyed_accessor_receiver(&self, name: &str) -> bool {
        self.lookup(name)
            .and_then(|ty| ty.non_pointer_struct(self.ctx))
            .and_then(|applied| self.structs.get(applied.symbol.as_str()))
            .and_then(|info| info.methods.get("__getitem_param__"))
            .is_some_and(|sigs| sigs.iter().any(|sig| !sig.decls().is_empty()))
    }

    /// The receiver type of a subscript-shaped Variant projection when the
    /// object is a Variant-typed place (a variable, or a field such as the
    /// self-hosted `Variant`'s `self._storage`); `None` for any other object.
    pub(super) fn variant_projection_receiver(
        &self,
        object: &Expr,
    ) -> Result<Option<AstType>, TypeError> {
        let ty = match &object.kind {
            ExprKind::Identifier(name) => self.lookup(name),
            ExprKind::Member { .. } => Some(self.infer(object)?),
            _ => None,
        };
        Ok(ty.filter(|ty| ty.variant_alternatives(self.ctx).is_some()))
    }

    /// Recognize the parameterized operations of the compiler-private
    /// `__VariantStorage` primitive: `isa`, `unsafe_get`, and the unchecked
    /// `unwrap`, as upstream's `_VariantStorage` declares them. The parser
    /// preserves their type arguments on the invoke; checked metadata
    /// records every selected tag.
    /// The `__VariantStorage` primitive's operation dispatch, reached through
    /// `infer_method_call` from both the parameterized `Invoke(Member)`
    /// spelling (`self._storage.unwrap[T]()`) and the ordinary method-call
    /// spelling for parameterless operations
    /// (`self._storage.get_discriminant()`). Only a `!kgen.variant`-typed
    /// receiver — the storage field of the bundled `Variant` struct — reaches
    /// it; every other receiver is `None`.
    pub(super) fn infer_variant_storage_method(
        &self,
        span: SourceSpan,
        object: &Expr,
        field: &str,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Option<Result<AstType, TypeError>> {
        // A type application is a static method receiver for the ordinary
        // method path.
        if self.parameter_application(object).is_some() {
            return None;
        }
        let object_ty = match self.infer(object) {
            Ok(ty) => ty,
            Err(error) => return Some(Err(error)),
        };
        let alternatives = match self.held_types(object_ty.variant_alternatives(self.ctx)?) {
            Ok(alternatives) => alternatives,
            Err(error) => return Some(Err(error)),
        };
        // An `enum`'s storage reads the index of its active case.
        if field == "get_discriminant" && self.enum_storage_allowed() {
            return Some(
                if param_args.is_empty() && args.is_empty() && kwargs.is_empty() {
                    self.record_variant_op(
                        span,
                        mojito_checked::checked::VariantOp::Tag { alternatives },
                    );
                    Ok(AstType::int(self.ctx))
                } else {
                    Err(TypeError::ArityMismatch {
                        name: "get_discriminant".to_string(),
                        expected: 0,
                        got: args.len() + kwargs.len(),
                    })
                },
            );
        }
        if !matches!(field, "isa" | "unwrap" | "unsafe_get") {
            return None;
        }
        Some((|| {
            if !kwargs.is_empty() {
                return Err(TypeError::BadCall {
                    func: format!("{}.{field}", LangItem::Variant.name()),
                    reason: "keyword arguments are not supported".to_string(),
                });
            }
            let record = |alternative: AstType| {
                let attributes = DeclaredAttributes::of_builtin(
                    &format!("{}.{field}", LangItem::Variant.name()),
                    T_PARAMS,
                    param_args,
                    types_attributes(param_args, &[self.held_type(alternative)?]),
                )?;
                self.record_declared_attributes(span.clone(), &attributes);
                Ok::<_, TypeError>(())
            };
            match field {
                "isa" => {
                    let (index, alternative) = self.variant_alternative(object_ty, param_args)?;
                    record(alternative)?;
                    if !args.is_empty() {
                        return Err(TypeError::ArityMismatch {
                            name: format!("{}.isa", LangItem::Variant.name()),
                            expected: 0,
                            got: args.len(),
                        });
                    }
                    self.record_variant_op(
                        span,
                        mojito_checked::checked::VariantOp::Is {
                            alternatives: alternatives.clone(),
                            index,
                        },
                    );
                    Ok(AstType::bool(self.ctx))
                }
                // `unsafe_get[T]()` — the unchecked projection read. The VM
                // still validates the tag deterministically; the result is a
                // value read of the payload (a Copyable alternative copies).
                "unsafe_get" => {
                    let (index, alternative) = self.variant_alternative(object_ty, param_args)?;
                    record(alternative)?;
                    if !args.is_empty() {
                        return Err(TypeError::ArityMismatch {
                            name: format!("{}.unsafe_get", LangItem::Variant.name()),
                            expected: 0,
                            got: args.len(),
                        });
                    }
                    self.record_variant_op(
                        span.clone(),
                        mojito_checked::checked::VariantOp::Get {
                            alternatives: alternatives.clone(),
                            index,
                        },
                    );
                    if self.is_implicitly_copyable(alternative) {
                        self.record_at(span).copy_place_value_use = true;
                    }
                    Ok(alternative)
                }
                "unwrap" => {
                    let (index, alternative) = self.variant_alternative(object_ty, param_args)?;
                    record(alternative)?;
                    if !args.is_empty() {
                        return Err(TypeError::ArityMismatch {
                            name: format!("{}.{field}", LangItem::Variant.name()),
                            expected: 0,
                            got: args.len(),
                        });
                    }
                    if !is_place_expr(object) {
                        return Err(TypeError::BadCall {
                            func: format!("{}.{field}", LangItem::Variant.name()),
                            reason: "consuming receiver must be an owned place".to_string(),
                        });
                    }
                    self.record_variant_op(
                        span.clone(),
                        mojito_checked::checked::VariantOp::Take {
                            alternatives: alternatives.clone(),
                            index,
                        },
                    );
                    self.record_interior_invalidation(span, object);
                    Ok(alternative)
                }
                _ => unreachable!("checked Variant operation"),
            }
        })())
    }

    pub(super) fn variant_alternative(
        &self,
        variant: AstType,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<(VariantIndex, AstType), TypeError> {
        if args.len() != 1 {
            return Err(TypeError::WrongTypeArgCount {
                name: "Variant operation".to_string(),
                expected: 1,
                got: args.len(),
            });
        }
        let requested =
            self.type_handle(&self.type_param_argument(&args[0], "Variant operation")?)?;
        let alternatives = variant.variant_alternatives(self.ctx).unwrap_or_default();
        self.variant_index(&alternatives, requested, |alternative| {
            alternative.is_equal_canon(self.ctx, requested)
        })?
        .map(|index| (index, requested))
        .ok_or_else(|| TypeError::TypeMismatch {
            expected: format!("one of {}", variant.display(self.printer())),
            found: requested.display(self.printer()).to_string(),
            context: "Variant operation type".to_string(),
        })
    }

    /// The alternative an operation selecting `selected` names: the first
    /// that `selects` admits, or, over a pack that is still a parameter,
    /// upstream's `_get_type_index[selected, *Ts]()`, which each
    /// instantiation closes (failing at a type the pack lacks).
    pub(super) fn variant_index(
        &self,
        alternatives: &[AstType],
        selected: AstType,
        selects: impl Fn(AstType) -> bool,
    ) -> Result<Option<VariantIndex>, TypeError> {
        let pack = match alternatives {
            [pack] => self.pack_list_reference(*pack),
            _ => None,
        };
        Ok(match pack {
            Some(pack) => Some(VariantIndex::Expr(self.param_context.pack_query(
                &pack,
                mojito_types::param_expr::PackQuery::IndexOf(
                    self.param_context.type_shape(self.held_type(selected)?),
                ),
            ))),
            None => alternatives
                .iter()
                .position(|alternative| selects(*alternative))
                .map(VariantIndex::Known),
        })
    }

    /// Infer a collection display against an expected collection type. Empty
    /// displays need this context to choose their family, and non-empty numeric
    /// displays need it to materialize elements (for example `{1, 2}` as
    /// `Set[Float64]`) instead of merely coercing the aggregate shell.
    ///
    /// Candidate scoring uses `record = false`; after overload selection the
    /// checked path repeats this with `record = true`, retaining the chosen
    /// root type and any element conversions for the HIR and the emitter.
    #[allow(clippy::too_many_lines, reason = "TODO: split this pass")]
    pub(super) fn infer_with_expected(
        &self,
        expression: &Expr,
        expected: AstType,
        record: bool,
    ) -> Result<AstType, TypeError> {
        // A slice literal's binding is judged against each parameter type
        // (`slice_literal_binding`); here it has its default type.
        if expression.is_slice_literal() {
            return self.infer(expression);
        }
        if let Some(ty) = self.synthetic_store_value_ty(expression) {
            return Ok(ty);
        }
        // A leading-dot contextual member chain resolves its `$contextual`
        // root against the expected type and checks the resolved chain,
        // under identities derived from the written chain's, as the
        // construction spelled for it, as upstream emits a leading-dot member
        // on the base type's reference; the arena hands HIR the construction.
        if contextual_root_span(expression).is_some() {
            let member = || contextual_member_name(expression);
            let base = match expected.non_pointer_struct(self.ctx) {
                Some(applied) => applied.symbol.clone(),
                None if expected.is_type_parameter(self.ctx) => {
                    return Err(TypeError::ContextualMember {
                        member: member(),
                        reason: format!(
                            "the expected type '{}' is generic; spell the base type explicitly",
                            expected.display(self.printer())
                        ),
                    });
                }
                None => {
                    return Err(TypeError::ContextualMember {
                        member: member(),
                        reason: format!(
                            "the expected type '{}' does not supply struct members; write the base type explicitly",
                            expected.display(self.printer())
                        ),
                    });
                }
            };
            // An expected type that applies parameters (`Result[Int,
            // String]`) roots the chain at that application, so a static
            // member call binds them as the spelled form does.
            let root = self
                .held_type(expected)?
                .kind()
                .as_non_pointer_struct()
                .filter(|(_, arguments)| !arguments.is_empty())
                .and_then(|(_, arguments)| {
                    arguments
                        .iter()
                        .map(|argument| match argument {
                            TyArg::Ty(ty) => mojito_types::ct::source_operand(ty, expression.span)
                                .map(mojito_ast::ast::ParamArg::Value),
                            _ => None,
                        })
                        .collect::<Option<Vec<_>>>()
                })
                .and_then(|args| mojito_ast::ast::named_subscript(&base, &args, expression.span))
                .map_or_else(
                    || ExprKind::Identifier(base.clone()),
                    |applied| applied.kind,
                );
            let rewritten = with_contextual_root(expression, &root);
            let ty = self.infer_with_expected(&rewritten, expected, record)?;
            if record {
                self.record_spelled_construction(expression, rewritten, ty)?;
            }
            return Ok(ty);
        }
        if let Some(selected) = self.selected_overload(expression, expected, record)? {
            return Ok(selected);
        }
        // A static read through its struct selects among its overloads by
        // the expected callable type, as a function name does.
        let contextual_function = expected.isa::<FuncType>(self.ctx);
        if contextual_function {
            let read = match &expression.kind {
                ExprKind::Member { object, field } => Some((&**object, field.as_str(), Vec::new())),
                _ => self
                    .static_method_bracket(expression)
                    .map(|bracket| (bracket.receiver, bracket.method, bracket.arguments)),
            };
            if let Some((receiver, method, arguments)) = read
                && let Some(value) = self.infer_static_method_value(
                    expression.source_span(),
                    (receiver, method),
                    &arguments,
                    Some(expected),
                    record,
                )?
            {
                return Ok(value);
            }
        }
        if contextual_function
            && matches!(
                expression.kind,
                ExprKind::Index { .. } | ExprKind::MultiIndex { .. }
            )
            && let Some((name, args)) = self.bracket_callable(expression)
            && self.value_parameter_in_scope(&name).is_none()
        {
            return self.bind_bracket_callable(expression, &name, &args, Some(expected), record);
        }
        // A brace with a keyword entry is upstream's initializer list at any
        // expected type: the construction of that type from its entries.
        if matches!(expression.kind, ExprKind::InitializerList { .. })
            && let Some(construction) = self.display_construction(expression, expected)
        {
            return self.infer_initializer_list(expression, construction?, expected, record);
        }
        // A tuple display a storage site emits under a tuple type
        // ([`Self::infer_in_context`]) checks each element contextually, so
        // an element may convert implicitly (`var t: Tuple[Int8, Int8] =
        // (1, 2)`). Anywhere else (a call argument, an operand, a list
        // display's element) upstream deduces the display's `Ts` first and
        // converts the whole tuple, so it infers plainly. A context
        // spreading a pack that is still a parameter (`Tuple[*Self.Ts]`, the
        // field of a variadic struct whose pack the display is about to
        // solve) has no element list yet, so the display infers plainly.
        if let (ExprKind::TupleLit(values), Some(expected_elements)) =
            (&expression.kind, expected.tuple_elements(self.ctx))
            && self
                .storage_contexts
                .borrow()
                .contains_key(&expression.source_span())
            && !expected_elements
                .iter()
                .any(|element| element.is_pack_spread(self.ctx))
        {
            // A display of another arity is natural, the whole tuple then
            // converting at its consumer.
            if values.len() != expected_elements.len() {
                return self.infer(expression);
            }
            // Each element is emitted converted to its element type before
            // the collector's call, which binds the converted values.
            for (value, element) in values.iter().zip(expected_elements) {
                let actual = self.infer_with_expected(value, element, false)?;
                if !self.value_coerces(actual, element)
                    && self
                        .implicit_conversion_target((actual, Some(value)), element)?
                        .is_none()
                {
                    return Err(TypeError::TypeMismatch {
                        expected: element.display(self.printer()).to_string(),
                        found: actual.display(self.printer()).to_string(),
                        context: "Tuple display element".to_string(),
                    });
                }
            }
            let construction = self
                .instance_construction(expression, expected, values.clone(), Vec::new())
                .ok_or_else(|| {
                    TypeError::InvariantViolation(format!(
                        "tuple display at '{expected}' has no construction",
                        expected = expected.display(self.printer())
                    ))
                })?;
            return self.infer_initializer_list(expression, construction, expected, record);
        }

        // A list display at any other type whose struct declares a list
        // literal initializer is upstream's `T(a, b, __list_literal__=None)`,
        // a dictionary display at any struct type is `T([k…], [v…],
        // __dict_literal__=None)`, a set display at a type declaring a set
        // literal initializer is `T(a, b, __set_literal__=None)`, and a brace
        // at any other type is its initializer list `T(a, b)`: the
        // construction of that type through ordinary overload resolution,
        // which solves any hole in the contextual type.
        if let Some(construction) = self.display_construction(expression, expected) {
            return self.infer_initializer_list(expression, construction?, expected, record);
        }
        self.infer(expression)
    }

    /// The type of the function that `expected` selects among those
    /// `expression` names; `None` when it names no overload set. Upstream's
    /// `OverloadSet::filterOverloadSetForValueType`.
    fn selected_overload(
        &self,
        expression: &Expr,
        expected: AstType,
        record: bool,
    ) -> Result<Option<AstType>, TypeError> {
        let ExprKind::Identifier(name) = &expression.kind else {
            return Ok(None);
        };
        if self.lookup_overloads(name).is_none() {
            return Ok(None);
        }
        self.infer_specialized_callable_value(
            expression.source_span(),
            CallableValueSource::Binding(name),
            &[],
            Some(expected),
            record,
        )
    }

    /// [`Self::infer`], where a name of an overload set selects one at the
    /// destination's type `expected`.
    pub(super) fn infer_toward(
        &self,
        expression: &Expr,
        expected: Option<AstType>,
    ) -> Result<AstType, TypeError> {
        if let Some(expected) = expected
            && let Some(selected) = self.selected_overload(expression, expected, true)?
        {
            return Ok(selected);
        }
        self.infer(expression)
    }

    /// Infer a value emitted under a contextual type, as upstream emits a
    /// storage site's value (a binding annotation, an assignment, a
    /// `return`, a store, a default): a conditional expression converts
    /// each arm to `expected` when every arm converts
    /// ([`Self::infer_conditional`]), and a tuple display converts each
    /// element to its element type, a nested display or conditional
    /// included. A call argument is emitted without one, so argument
    /// sites keep [`Self::infer_with_expected`].
    pub(super) fn infer_in_context(
        &self,
        expression: &Expr,
        expected: AstType,
        record: bool,
    ) -> Result<AstType, TypeError> {
        self.mark_storage_contexts(expression, expected);
        self.infer_with_expected(expression, expected, record)
    }

    /// Infer the common element type of a non-empty list of expressions: numeric
    /// elements unify (widening literals), non-numeric elements must match; the
    /// result is materialized (a literal → its concrete default).
    /// The stored type of one collection or tuple element or key: a literal
    /// default, or the target a `@__nonmaterializable` struct names, as
    /// upstream's deduction materializes one.
    pub(super) fn materialized_element_ty(&self, element: &Expr) -> Result<AstType, TypeError> {
        let ty = self.infer(element)?;
        if self.materializes_by_construction(ty) {
            self.materialize_at(ty, element.source_span())
        } else {
            Ok(ty.default_literal(self.ctx))
        }
    }

    /// Record that walrus `expression` has type `ty`, and whether it yields
    /// the value it stores rather than its destination.
    fn record_walrus(&self, expression: &Expr, ty: AstType) -> Result<(), TypeError> {
        let yields_value = self.register_passability(ty) == RegisterPassability::Proven;
        let ty = self.held_type(ty)?;
        let mut facts = self.record_at(expression.source_span());
        facts.ty = Some(ty);
        facts.register_passable_result = yields_value;
        Ok(())
    }

    /// A display or comprehension element's type, as
    /// [`Self::materialized_element_ty`] deduces it, with a numeric
    /// literal's materialization recorded: the element is the argument of
    /// upstream's `Tuple.__init__(var *args: *Ts)` or
    /// `result.append(element)` at the deduced type, which converts it.
    fn recorded_element_ty(&self, element: &Expr) -> Result<AstType, TypeError> {
        let found = self.infer(element)?;
        let ty = self.materialized_element_ty(element)?;
        if found.is_numeric_literal(self.ctx) && !ty.is_equal_canon(self.ctx, found) {
            self.record_literal_materializations(element, found, ty)?;
        }
        Ok(ty)
    }

    /// The element type of a list or set display, as upstream's
    /// `unifyOperands` finds it: each element is inferred without context
    /// and merged into the first ([`Self::common_type`]), which a run-time
    /// display materializes after each merge (`[1, 1, 2.5]` is a list of
    /// `Int`); every element then converts to the result. Two aggregates
    /// that differ only in which elements are still literals merge in
    /// their materialized form, as upstream's tuple display materializes
    /// (`[(1, 2), (3, n)]` is a list of `Tuple[Int, Int]`).
    pub(super) fn infer_list_elem(&self, elems: &[Expr]) -> Result<AstType, TypeError> {
        let element_tys = elems
            .iter()
            .map(|value| self.infer(value))
            .collect::<Result<Vec<_>, _>>()?;
        let (first, rest) = element_tys.split_first().ok_or_else(|| {
            TypeError::InvariantViolation("empty list reached non-empty inference".to_string())
        })?;
        let mut element = *first;
        // Two struct elements over literal arguments default them, as
        // deduction materializes a literal argument; a literal element is
        // itself a struct, which merges through `findCommonType` as a
        // conditional's arms do (`[1, 2.5]` is ambiguous).
        let defaults_arguments = |ty: AstType| {
            ty.non_pointer_struct(self.ctx).is_some() && !ty.is_numeric_literal(self.ctx)
        };
        for ty in rest {
            let (left, right) = if !element.is_equal_canon(self.ctx, *ty)
                && defaults_arguments(element)
                && defaults_arguments(*ty)
            {
                (
                    element.default_literal(self.ctx),
                    ty.default_literal(self.ctx),
                )
            } else {
                (element, *ty)
            };
            element =
                self.common_type(left, right, None)?
                    .into_result(self.printer(), left, right)?;
            if self.crosses_to_runtime()
                && let Some(target) = self.merge_target(element)
            {
                element = target;
            }
        }
        // A `@__nonmaterializable` element materializes in every display,
        // as upstream's `StringLiteral` does to `String`.
        if self.materializes_by_construction(element) {
            let mut materialized = element;
            for (value, ty) in elems.iter().zip(&element_tys) {
                materialized = self.materialize_at(*ty, value.source_span())?;
            }
            return Ok(materialized);
        }
        let element = element.default_literal(self.ctx);
        for (value, ty) in elems.iter().zip(&element_tys) {
            if self.materializes_by_construction(*ty)
                && self
                    .materialization_target(*ty)
                    .is_some_and(|target| target.is_equal_canon(self.ctx, element))
            {
                self.materialize_at(*ty, value.source_span())?;
            } else if !ty.is_equal_canon(self.ctx, element) {
                self.record_implicit_conversion(value, *ty, element)?;
            }
        }
        Ok(element)
    }

    /// The lowered `__init__` of the struct `name` that takes a display's
    /// elements as its positional collector, as a tuple display's
    /// construction calls it (`Tuple(a, b)`).
    pub(super) fn collector_constructor(&self, name: &str) -> Option<String> {
        self.structs
            .get(name)
            .and_then(|info| info.methods.get("__init__"))
            .and_then(|sigs| sigs.iter().find(|sig| sig.variadic.is_some()))
            .map(|sig| {
                method_lowered_name(name, "__init__", sig, self.self_instance_ty(name).as_ref())
            })
    }

    /// Record the construction comprehension `span` of `target` lowers as:
    /// upstream's `emitComprehension` builds `var result = Collection()`
    /// through the zero-argument constructor, then inserts each element by
    /// `append`, `add`, or `__setitem__`.
    pub(super) fn record_comprehension_construction(
        &self,
        span: SourceSpan,
        target: AstType,
    ) -> Result<(), TypeError> {
        let Some(applied) = target.non_pointer_struct(self.ctx) else {
            return Ok(());
        };
        let name = applied.symbol.as_str();
        let insert = if target.list_element(self.ctx).is_some() {
            format!("{name}.append")
        } else if target.set_element(self.ctx).is_some() {
            format!("{name}.add")
        } else if target.dict_elements(self.ctx).is_some() {
            format!("{name}.__setitem__")
        } else {
            return Err(TypeError::InvariantViolation(format!(
                "comprehension builds non-collection '{}'",
                target.display(self.printer())
            )));
        };
        let constructor = self.empty_constructor(target)?;
        self.set_collection_construction(span, &self.held_type(target)?, insert, constructor);
        Ok(())
    }

    /// The exact lowered `__init__` overload of `target`'s struct that
    /// `is_literal` picks out by its marker keyword, with whether its `where`
    /// clause holds under `target`'s arguments.
    pub(super) fn literal_constructor(
        &self,
        target: AstType,
        is_literal: fn(&[String], bool) -> bool,
    ) -> Option<(String, Result<(), TypeError>)> {
        let applied = target.non_pointer_struct(self.ctx)?;
        let name = applied.symbol.as_str();
        let info = self.structs.get(name)?;
        let sig = info
            .methods
            .get("__init__")?
            .iter()
            .find(|sig| is_literal(&sig.names, sig.variadic.is_some()))?;
        let arguments = self.seam.arguments(&applied.args).ok()?;
        let struct_arguments = super::comptime_validation::positional_pack_arguments(
            &info.decls(),
            &info.view_arguments(&arguments),
        )
        .into_owned();
        let mut environment = ConstraintEnvironment::declared(&sig.decls(), &[]);
        environment.bind_declared(&info.decls(), &struct_arguments);
        let available = sig.availability.iter().try_for_each(|constraint| {
            self.validate_constraint_in_environment(name, constraint, &environment)
        });
        let constructor =
            method_lowered_name(name, "__init__", sig, self.self_instance_ty(name).as_ref());
        Some((constructor, available))
    }

    /// Whether a set display at `ty` is the construction `ty(a, b,
    /// __set_literal__=None)` the checker spells: `ty`'s struct declares
    /// that initializer.
    pub(super) fn set_literal_constructs(&self, ty: AstType) -> bool {
        ty.non_pointer_struct(self.ctx)
            .and_then(|applied| self.structs.get(applied.symbol.as_str()))
            .and_then(|info| info.methods.get("__init__"))
            .is_some_and(|sigs| {
                sigs.iter().any(|sig| {
                    mojito_symbol::symbol::is_set_literal_constructor(
                        &sig.names,
                        sig.variadic.is_some(),
                    )
                })
            })
    }

    /// Whether an empty `{}` at `ty` is the dictionary literal construction
    /// `ty([], [], __dict_literal__=None)`, upstream's first choice for an
    /// empty brace at an inferred type: `ty`'s struct declares that
    /// initializer and its `where` clause holds under `ty`'s arguments.
    pub(super) fn dict_literal_constructs(&self, ty: AstType) -> bool {
        self.literal_constructor(ty, mojito_symbol::symbol::is_dict_literal_constructor)
            .is_some_and(|(_, available)| available.is_ok())
    }

    /// Whether a list display at `ty` is the construction `ty(a, b,
    /// __list_literal__=None)` the checker spells: `ty`'s struct (`SIMD`
    /// for a vector) declares that initializer.
    pub(super) fn list_literal_constructs(&self, ty: AstType) -> bool {
        let info = if ty.is_simd(self.ctx) {
            self.structs.get(LangItem::Simd.linked())
        } else {
            ty.non_pointer_struct(self.ctx)
                .and_then(|applied| self.structs.get(applied.symbol.as_str()))
        };
        info.and_then(|info| info.methods.get("__init__"))
            .is_some_and(|sigs| {
                sigs.iter().any(|sig| {
                    mojito_symbol::symbol::is_list_literal_constructor(
                        &sig.names,
                        sig.variadic.is_some(),
                    )
                })
            })
    }

    /// A refined initializer's own parameters `own` (`Array`'s
    /// `__literal_size__`) bound where its `out self` type `refined`
    /// (`Array[Self.T, __literal_size__]`) meets the instance `target` it
    /// constructs, as a call binds them at its result. `None` when the
    /// refinement does not construct `target`.
    pub(super) fn refined_self_binding(
        &self,
        name: &str,
        own: &[ParamDecl],
        refined: AstType,
        target: AstType,
    ) -> Option<BoundParameters> {
        let arguments = self
            .held_arguments(&target.non_pointer_struct(self.ctx)?.args)
            .ok()?;
        let refined = self.held_type(refined).ok()?;
        let refined = self.substitute_at(&refined, self.structs.get(name)?, &arguments);
        let bound = self
            .resolve_use_params(
                name,
                own,
                &[],
                &[self.type_handle(&refined).ok()?],
                &[target],
            )
            .ok()?;
        let values = super::type_resolution::DependentValues::own(own, &bound.arguments);
        let constructed = self
            .resolve_dependent_ty(&bound.subst.rebound(&self.seam, &refined), &values)
            .ok()?;
        self.type_handle(&constructed)
            .is_ok_and(|constructed| constructed.is_equal_canon(self.ctx, target))
            .then_some(bound)
    }

    /// Record that the comprehension at `span` builds `target` by
    /// `constructor`, then `insert` per element
    /// ([`mojito_checked::checked::CheckedConstruction::Collection`]).
    fn set_collection_construction(
        &self,
        span: SourceSpan,
        target: &Ty,
        insert: String,
        constructor: String,
    ) {
        self.record_construction(
            span,
            mojito_checked::checked::CheckedConstruction::Collection(Box::new(
                mojito_checked::checked::CollectionConstruction {
                    target: target.clone(),
                    insert,
                    constructor,
                },
            )),
        );
    }

    /// Type a `List` construction: `List[T](args)` (explicit element type) or
    /// `List(args)` (element type inferred from the arguments — non-empty).
    pub(super) fn infer_list_construction(
        &self,
        span: &SourceSpan,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
    ) -> Result<AstType, TypeError> {
        if !param_args.is_empty() {
            let (collection, attributes) = self.list_type(param_args)?;
            self.record_declared_attributes(span.clone(), &attributes);
            let collection = self.type_handle(&collection)?;
            let element = collection
                .list_element(self.ctx)
                .expect("List type construction has one type argument");
            for (i, arg) in args.iter().enumerate() {
                let aty = if self.type_contains_reference(element) {
                    self.infer_storage_value(arg, element)?
                } else {
                    self.infer(arg)?
                };
                if !self.storage_value_coerces(aty, element) {
                    return Err(TypeError::TypeMismatch {
                        expected: element.display(self.printer()).to_string(),
                        found: aty.display(self.printer()).to_string(),
                        context: format!("element {} of List", i + 1),
                    });
                }
                self.record_literal_materializations(arg, aty, element)?;
            }
            return Ok(AstType::list_of(self.ctx, element));
        }
        if args.is_empty() {
            return Err(TypeError::CannotInferTypeParam {
                name: LangItem::List.name().to_string(),
                param: "T".to_string(),
            });
        }
        Ok(AstType::list_of(self.ctx, self.infer_list_elem(args)?))
    }

    /// Type `Tuple(args...)` (element types inferred) and
    /// `Tuple[T1, ..., Tn](args...)` (fixed, element-wise checked).
    pub(super) fn infer_tuple_construction(
        &self,
        span: &SourceSpan,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
    ) -> Result<AstType, TypeError> {
        if param_args.is_empty() {
            return args
                .iter()
                .map(|arg| self.held_type(self.materialized_element_ty(arg)?))
                .collect::<Result<Vec<_>, _>>()
                .and_then(|elements| self.type_handle(&nominal_tuple_type(elements)));
        }
        let (tuple, attributes) = self.tuple_type(param_args)?;
        self.record_declared_attributes(span.clone(), &attributes);
        // `Tuple[T0, ...]()` is the default construction: the specialization's
        // own `Defaultable` initializer once the discovery pass has
        // materialized it, and the canonical type before, as the request.
        if args.is_empty() {
            return self.type_handle(&tuple);
        }
        let elements = tuple_elements(&tuple)
            .expect("Tuple type construction has type arguments")
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        if elements.len() != args.len() {
            return Err(TypeError::ArityMismatch {
                name: LangItem::Tuple.name().to_string(),
                expected: elements.len(),
                got: args.len(),
            });
        }
        for (index, (argument, declared)) in args.iter().zip(&elements).enumerate() {
            let expected = self.type_handle(declared)?;
            let actual = if self.type_contains_reference(expected) {
                self.infer_storage_value(argument, expected)?
            } else {
                self.infer(argument)?
            };
            // A literal element converts to the nominal element it spells
            // (`"two"` where a `String` is declared), as a stored display
            // element does.
            if !self.storage_value_coerces(actual, expected)
                && !self.record_constructor_conversion(argument, actual, expected)?
            {
                return Err(TypeError::TypeMismatch {
                    expected: declared.to_string(),
                    found: actual.display(self.printer()).to_string(),
                    context: format!("element {} of Tuple", index + 1),
                });
            }
        }
        self.type_handle(&mojito_types::types::tuple_type(elements))
    }

    /// `storage[id]` over an `enum`'s storage: the payload of case `id`, a
    /// compile-time `Int` (the generated `_unsafe_get_union_payload[id]`'s
    /// own parameter), as upstream's `payload_ptr[id]()` addresses it. Over
    /// a symbolic `id` the payload's type is the selection of `id` among the
    /// case types, which each instance closes, a type of `AnyType` as the
    /// storage's `!kgen.variant` holds its payloads.
    fn infer_enum_payload_projection(
        &self,
        expr: &Expr,
        alternatives: Vec<AstType>,
        index: &Expr,
    ) -> Result<AstType, TypeError> {
        let case = self.compile_dependent_ct_expr(index)?;
        let (index, payload) =
            if let Some(known) = case.as_i64().and_then(|case| usize::try_from(case).ok()) {
                (
                    VariantIndex::Known(known),
                    alternatives.get(known).copied().ok_or_else(|| {
                        TypeError::InvariantViolation(format!(
                            "enum case {known} is out of range for {} case(s)",
                            alternatives.len()
                        ))
                    })?,
                )
            } else {
                let selected = self
                    .param_context
                    .select_as(
                        self.held_types(alternatives.clone())?,
                        &case,
                        &MetaTy::Trait(self.held_type(self.binder_trait_type(&[]))?),
                    )
                    .map_err(param_error)?;
                (
                    VariantIndex::Expr(case),
                    self.type_handle(&mojito_types::types::DependentType::resolve(selected))?,
                )
            };
        self.record_variant_op(
            expr.source_span(),
            mojito_checked::checked::VariantOp::Project {
                alternatives: self.held_types(alternatives)?,
                index,
                interior: None,
            },
        );
        self.record_interior_reference(expr.source_span(), expr, "value");
        Ok(payload)
    }

    /// `__EnumStorage[T0, ...](payload, index=i)`: case `i` of an enum's
    /// storage, whose payload converts to `Ti` as an argument does. The
    /// index is a literal the generated case member spells.
    pub(super) fn infer_enum_storage_construction(
        &self,
        span: SourceSpan,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<AstType, TypeError> {
        let (storage, attributes) = self.enum_storage_type(param_args)?;
        self.record_declared_attributes(span.clone(), &attributes);
        let storage = self.type_handle(&storage)?;
        let alternatives = storage.variant_alternatives(self.ctx).ok_or_else(|| {
            TypeError::InvariantViolation(
                "enum storage construction did not produce a variant".to_string(),
            )
        })?;
        let index = match (args, kwargs) {
            (
                [_],
                [
                    mojito_ast::ast::KwArg {
                        name,
                        value:
                            Expr {
                                kind: ExprKind::Int(index),
                                ..
                            },
                    },
                ],
            ) if name == "index" => index.to_u64().and_then(|index| usize::try_from(index).ok()),
            _ => None,
        };
        let Some((index, payload)) =
            index.and_then(|index| alternatives.get(index).map(|payload| (index, *payload)))
        else {
            return Err(TypeError::BadCall {
                func: mojito_types::types::ENUM_STORAGE_TYPE_NAME.to_string(),
                reason: "expected one payload and a literal 'index' naming a case".to_string(),
            });
        };
        let actual = self.infer(&args[0])?;
        if !self.record_implicit_conversion(&args[0], actual, payload)? {
            return Err(TypeError::TypeMismatch {
                expected: payload.display(self.printer()).to_string(),
                found: actual.display(self.printer()).to_string(),
                context: "enum case payload".to_string(),
            });
        }
        self.check_consuming(&args[0], actual, "enum case payload")?;
        self.record_variant_op(
            span,
            mojito_checked::checked::VariantOp::Make {
                alternatives: self.held_types(alternatives)?,
                index: VariantIndex::Known(index),
            },
        );
        Ok(storage)
    }

    pub(super) fn infer_variant_construction(
        &self,
        span: SourceSpan,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<AstType, TypeError> {
        // `Variant[...](init_with=factory)`: the placement constructor. The
        // zero-parameter factory's result type selects the alternative (an
        // infer-only parameter upstream), and the result lands directly in
        // storage — no `Movable` requirement on the alternative.
        if let [kwarg] = kwargs
            && kwarg.name == "init_with"
        {
            if !args.is_empty() {
                return Err(TypeError::ArityMismatch {
                    name: LangItem::Variant.name().to_string(),
                    expected: 0,
                    got: args.len(),
                });
            }
            let (variant, attributes) = self.variant_type(param_args)?;
            self.record_declared_attributes(span.clone(), &attributes);
            let variant = self.type_handle(&variant)?;
            let alternatives = self.constructed_alternatives(variant)?;
            let factory = self.infer(&kwarg.value)?;
            let selected = match self.placement_factory_result(factory) {
                Some(ret) => self
                    .variant_index(&alternatives, ret, |alternative| {
                        self.converts_by_origins(ret, alternative)
                    })?
                    .map(|index| (index, ret)),
                None => None,
            };
            let Some((index, payload)) = selected else {
                return Err(TypeError::TypeMismatch {
                    expected: "def() -> T for one alternative T".to_string(),
                    found: factory.display(self.printer()).to_string(),
                    context: "'init_with' factory for 'Variant'".to_string(),
                });
            };
            self.record_variant_op(
                span,
                mojito_checked::checked::VariantOp::MakeInitWith {
                    alternatives: self.held_types(alternatives)?,
                    index,
                    payload: self.held_type(payload)?,
                },
            );
            return Ok(variant);
        }
        if !kwargs.is_empty() {
            return Err(TypeError::BadCall {
                func: LangItem::Variant.name().to_string(),
                reason: "keyword arguments are not supported".to_string(),
            });
        }
        if args.len() != 1 {
            return Err(TypeError::ArityMismatch {
                name: LangItem::Variant.name().to_string(),
                expected: 1,
                got: args.len(),
            });
        }
        let (variant, attributes) = self.variant_type(param_args)?;
        self.record_declared_attributes(span.clone(), &attributes);
        let variant = self.type_handle(&variant)?;
        let alternatives = self.constructed_alternatives(variant)?;
        let actual = self.infer(&args[0])?;
        // Over a pack that is still a parameter, the payload's materialized
        // type selects the alternative, as the pin's `__init__[T]` does;
        // each instantiation closes which one it is.
        if let [pack] = alternatives.as_slice()
            && pack.is_pack_spread(self.ctx)
        {
            let payload = actual.default_literal(self.ctx);
            let index = self
                .variant_index(&alternatives, payload, |_| false)?
                .ok_or_else(|| {
                    TypeError::InvariantViolation(
                        "a pack-spread Variant selects a symbolic alternative".to_string(),
                    )
                })?;
            self.record_variant_op(
                span,
                mojito_checked::checked::VariantOp::Make {
                    alternatives: self.held_types(alternatives)?,
                    index,
                },
            );
            return Ok(variant);
        }
        let exact: Vec<_> = alternatives
            .iter()
            .enumerate()
            .filter(|(_, alternative)| alternative.is_equal_canon(self.ctx, actual))
            .collect();
        // A bare literal first materializes to its ordinary scalar type. Current
        // Mojo therefore chooses `Int` for `Variant[Int, UInt](1)` instead of
        // treating both numeric conversions as equally good.
        let materialized = actual.default_literal(self.ctx);
        let materialized_exact: Vec<_> = alternatives
            .iter()
            .enumerate()
            .filter(|(_, alternative)| alternative.is_equal_canon(self.ctx, materialized))
            .collect();
        // The last tier also admits a user-defined implicit conversion
        // (`StringLiteral` to the nominal `String` alternative), recorded on
        // the payload below like a constructor argument's.
        let candidates: Vec<_> = if !exact.is_empty() {
            exact
        } else if !materialized_exact.is_empty() {
            materialized_exact
        } else {
            alternatives
                .iter()
                .enumerate()
                .filter(|(_, alternative)| {
                    let alternative = **alternative;
                    self.value_coerces(actual, alternative)
                        || self
                            .implicit_conversion_target((actual, None), alternative)
                            .ok()
                            .flatten()
                            .is_some()
                })
                .collect()
        };
        let [(index, selected)] = candidates[..] else {
            return Err(TypeError::BadCall {
                func: LangItem::Variant.name().to_string(),
                reason: if candidates.is_empty() {
                    format!(
                        "'{actual}' is not one of its declared alternatives",
                        actual = actual.display(self.printer())
                    )
                } else {
                    format!(
                        "'{actual}' matches more than one declared alternative",
                        actual = actual.display(self.printer())
                    )
                },
            });
        };
        if !self.record_implicit_conversion(&args[0], actual, *selected)? {
            return Err(TypeError::TypeMismatch {
                expected: selected.display(self.printer()).to_string(),
                found: actual.display(self.printer()).to_string(),
                context: "Variant payload".to_string(),
            });
        }
        self.record_variant_op(
            span,
            mojito_checked::checked::VariantOp::Make {
                alternatives: self.held_types(alternatives.clone())?,
                index: VariantIndex::Known(index),
            },
        );
        Ok(variant)
    }

    /// The alternatives of the storage [`Self::variant_type`] resolved.
    fn constructed_alternatives(&self, variant: AstType) -> Result<Vec<AstType>, TypeError> {
        variant.variant_alternatives(self.ctx).ok_or_else(|| {
            TypeError::InvariantViolation(
                "Variant type construction did not produce a variant".to_string(),
            )
        })
    }

    /// The result type of an `init_with` placement factory: a zero-parameter,
    /// non-raising callable, or a type parameter bounded by one.
    fn placement_factory_result(&self, factory: AstType) -> Option<AstType> {
        let func =
            (factory.callable_bound(self.ctx).unwrap_or(factory)).dyn_cast::<FuncType>(self.ctx)?;
        let spelled = SignatureTypes::of(self.ctx, &func);
        (spelled.arguments.is_empty() && !func.metadata.effects.throws)
            .then_some(spelled.result)
            .flatten()
    }

    /// Whether an uncontextualized display may store its callable element
    /// type. Thin function values store as a fixed-size array of that thin
    /// type, as current Mojo does; a closure's storage is a struct, which
    /// stores as any struct value does. A `capturing[...]` callable has no
    /// run-time value, so it is not a storable element.
    fn check_callable_display_element(&self, element: AstType) -> Result<(), TypeError> {
        let stored = element.dyn_cast::<FuncType>(self.ctx).is_some_and(|func| {
            !matches!(
                func.metadata.origins.environment,
                PayloadEnvironment::Capturing(_)
            )
        });
        if stored {
            return Ok(());
        }
        super::type_resolution::reject_stored_callable_type(
            self.ctx,
            element,
            "a collection display element",
        )
    }

    /// The metatype of a type binder or a trait named as an expression, as
    /// upstream types the reference: a binder `T: Copyable` reads as a
    /// `Copyable` value, and a trait, a trait constant, or a `&`
    /// composition of them as its `AnyTrait` metatype, and any other type
    /// (`Int`, an alias of one) as its `AnyStruct` metatype. None has a
    /// run-time form: a discard of one lowers to nothing, and any other use
    /// is the metatype's conversion or method diagnostic. `None` when
    /// `name` denotes no type.
    fn type_name_metatype(&self, expr: &Expr, name: &str) -> Option<Result<AstType, TypeError>> {
        if let Some(value) = self.trait_value(expr) {
            return Some(value.map(|value| AstType::trait_metatype(self.ctx, value.ty)));
        }
        if let Some(binder) = self.lookup_tparam(name).map(|ty| self.asked(&ty))
            && binder.type_binder(self.ctx).is_some()
        {
            return Some(Ok(self.metatype_of(binder)));
        }
        // A read of `_` is of the discard pattern, never the inference hole.
        (name != "_" && self.denotes_type_value(expr))
            .then(|| self.denoted_type(expr, "a type read as a value"))
            .map(|ty| ty.map(|ty| self.metatype_of(ty.handle())))
    }

    /// The type of a read of `name`, a value binder of the declaration
    /// whose signature is being typed (`n` in `x: Int if n > 0 else g()`
    /// over `[n: Int]`), as upstream's `emitExprType` emits an annotation
    /// with the declaration's parameters in scope: the binder's value type,
    /// the read its parameter value. A body binds its binders as variables
    /// first; an enclosing struct's own parameter is read through `Self`.
    /// `None` when `name` is no value binder in scope.
    fn signature_binder_read(&self, expr: &Expr, name: &str) -> Option<Result<AstType, TypeError>> {
        if self.is_enclosing_struct_param(name) {
            return None;
        }
        let value = self.value_parameter_in_scope(name)?;
        let ty = value.meta().value_ty()?;
        self.record_param_read(expr.source_span(), value, None);
        Some(self.type_handle(&ty))
    }

    /// `found`, unless `value` is a run-time call returning `!kgen.deferred`
    /// outside a body returning one: such a callee runs only at compile
    /// time, and the pin cannot lower its run-time call.
    fn reject_runtime_deferred_call(
        &self,
        value: &Expr,
        found: AstType,
    ) -> Result<AstType, TypeError> {
        let callee = match &value.kind {
            ExprKind::Call { name, .. } => name,
            ExprKind::MethodCall { method, .. } => method,
            _ => return Ok(found),
        };
        if found.isa::<DeferredType>(self.ctx)
            && self.crosses_to_runtime()
            && self.deferred_result_bodies.last() != Some(&true)
        {
            return Err(super::comptime_validation::kgen_deferred_runtime_call(
                callee,
            ));
        }
        Ok(found)
    }

    /// Mark each conditional expression and tuple display `expression`
    /// emits under `expected`: itself, and a tuple display's elements under
    /// a tuple type's.
    fn mark_storage_contexts(&self, expression: &Expr, expected: AstType) {
        match &expression.kind {
            ExprKind::IfExpr { .. } => {
                self.storage_contexts
                    .borrow_mut()
                    .insert(expression.source_span(), expected);
            }
            ExprKind::TupleLit(values) => {
                self.storage_contexts
                    .borrow_mut()
                    .insert(expression.source_span(), expected);
                if let Some(elements) = expected.tuple_elements(self.ctx)
                    && elements.len() == values.len()
                {
                    for (value, element) in values.iter().zip(elements) {
                        self.mark_storage_contexts(value, element);
                    }
                }
            }
            _ => {}
        }
    }

    /// Type `then_branch if cond else else_branch` as upstream emits it.
    /// Each arm is inferred without context, and the arms merge as
    /// upstream's `coerceTypesToEachOther` merges them
    /// ([`Self::coerce_to_each_other`]), a contextual type
    /// ([`Self::infer_in_context`]) taking part as its fourth step. Arms that
    /// are both places yield a reference to the one selected
    /// ([`Self::selected_reference`]), which the consumer borrows or copies.
    /// A parameter-valued condition is checked as a `comptime if` condition
    /// is, its then arm under the conformances it proves and its else arm
    /// under those its failure proves.
    fn infer_conditional(
        &self,
        expr: &Expr,
        cond: &Expr,
        then_branch: &Expr,
        else_branch: &Expr,
    ) -> Result<AstType, TypeError> {
        let contextual = self
            .storage_contexts
            .borrow()
            .get(&expr.source_span())
            .copied();
        let (tt, et) = if self.parameter_valued_condition(cond) {
            let condition = self.check_comptime_condition(cond, ComptimeTest::If)?;
            self.record_at(expr.source_span()).comptime_conditional = true;
            self.assume_condition(cond, &condition)?;
            let tt = self.infer_toward(then_branch, contextual);
            self.pop_assumptions();
            let tt = tt?;
            self.assume_arm(None, &[(cond.clone(), condition)])?;
            let et = self.infer_toward(else_branch, contextual);
            self.pop_assumptions();
            (tt, et?)
        } else {
            self.expect_bool(cond, "conditional-expression condition")?;
            (
                self.infer_toward(then_branch, contextual)?,
                self.infer_toward(else_branch, contextual)?,
            )
        };
        if tt.is_equal_canon(self.ctx, et)
            && let Some(reference) = self.selected_reference(then_branch, else_branch)
        {
            self.record_at(expr.source_span()).reference_result = Some(reference);
            return Ok(tt);
        }
        for (arm, ty) in [(then_branch, tt), (else_branch, et)] {
            self.copy_selected_place(arm, ty, "conditional-expression arm")?;
        }
        let ty = self
            .coerce_to_each_other(then_branch, tt, else_branch, et, contextual)?
            .into_result(self.printer(), tt, et)?;
        // A result only possibly register-passable (a parameter, a
        // conditional conformance) is stored, as upstream's
        // parse-time `isRegisterPassable` does in a generator.
        if self.register_passability(ty) == RegisterPassability::Proven {
            self.record_at(expr.source_span()).register_passable_result = true;
        }
        Ok(ty)
    }
}

/// The first member name after the leading dot, for diagnostics.
pub(super) fn contextual_member_name(expression: &Expr) -> String {
    let mut current = expression;
    let mut member = String::from("member");
    loop {
        match &current.kind {
            ExprKind::Identifier(_) => return member,
            ExprKind::Member { object, field } => {
                member.clone_from(field);
                current = object;
            }
            ExprKind::MethodCall { object, method, .. } => {
                member.clone_from(method);
                current = object;
            }
            ExprKind::Index { object, .. } => current = object,
            ExprKind::Invoke { callee, .. } => current = callee,
            _ => return member,
        }
    }
}

/// The error for a type application read as a runtime value
/// (`print(Pair[1, 2])`): a type is only valid as a static-method receiver
/// (`Pointer[T, o].unsafe_dangling()`), typed in `infer_method_call`.
pub(super) fn type_read_as_value(name: &str) -> TypeError {
    TypeError::TypeMismatch {
        expected: "a value".to_string(),
        found: format!("the type '{name}[…]'"),
        context: "a parameterized type is not a value".to_string(),
    }
}

/// A clone of `expression` whose `$contextual` chain root is replaced by the
/// resolved base `base`, as upstream emits a leading-dot member on the base
/// type's reference. Spans are kept; every spine node and the resolved root
/// take identities derived from the written ones, so the resolved chain is a
/// distinct occurrence set, and the synthesized parts of an applied root
/// derive from the root's. Arguments, keywords, and index keys stay the
/// written occurrences.
pub(super) fn with_contextual_root(expression: &Expr, base: &ExprKind) -> Expr {
    fn resolve(expression: &mut Expr, base: &ExprKind) {
        expression.syntax_id = mojito_common::token::SyntaxId::derived(
            expression.syntax_id,
            CONTEXTUAL_RESOLUTION_ORDINAL,
        );
        match &mut expression.kind {
            ExprKind::Identifier(name) if name == mojito_ast::ast::CONTEXTUAL_SENTINEL => {
                let resolved = expression.syntax_id;
                expression.kind = base.clone();
                mojito_ast::visit::walk_expr_mut(
                    &mut mojito_ast::visit::DerivedIdentities {
                        parent: resolved,
                        next: 1,
                    },
                    expression,
                );
                expression.syntax_id = resolved;
            }
            ExprKind::Member { object, .. }
            | ExprKind::MethodCall { object, .. }
            | ExprKind::Index { object, .. } => resolve(object, base),
            ExprKind::Invoke { callee, .. } => resolve(callee, base),
            _ => {}
        }
    }
    let mut rewritten = expression.clone();
    if contextual_root_span(expression).is_some() {
        resolve(&mut rewritten, base);
    }
    rewritten
}

/// The lambda a compile-time argument `argument` is, by position or by
/// keyword.
fn parameter_lambda(argument: &mojito_ast::ast::ParamArg) -> Option<&Expr> {
    match argument {
        mojito_ast::ast::ParamArg::Value(expression)
            if matches!(expression.kind, ExprKind::Lambda { .. }) =>
        {
            Some(expression)
        }
        mojito_ast::ast::ParamArg::Named { value, .. } => parameter_lambda(value),
        mojito_ast::ast::ParamArg::Value(_) => None,
    }
}

/// The ordinal of a leading-dot chain's resolved node among the occurrences
/// derived from its written node, past every ordinal a construction spelled
/// for the written node derives, so the resolved chain and the written one
/// are distinct occurrences with distinct facts.
const CONTEXTUAL_RESOLUTION_ORDINAL: u32 = u32::MAX - 68;

/// How a diagnostic names an invocation's callee: an element read of a
/// name or a field (`xs[0](3)`, `h.items[0](5)`) as `xs[…]`, any other
/// expression as `<callable>`.
fn callee_label(callee: &Expr) -> String {
    let (ExprKind::Index { object, .. } | ExprKind::MultiIndex { object, .. }) = &callee.kind
    else {
        return "<callable>".to_string();
    };
    match &object.kind {
        ExprKind::Identifier(name) | ExprKind::Member { field: name, .. } => format!("{name}[…]"),
        _ => "<callable>".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_ast::ast::{CONTEXTUAL_SENTINEL, ParamArg, named_subscript};
    use mojito_common::token::SyntaxId;

    /// `.make(1).brighten()`: the written chain and the argument `1`.
    fn leading_dot_chain() -> (Expr, SyntaxId) {
        let span = (0, 1);
        let root = Expr::new(ExprKind::Identifier(CONTEXTUAL_SENTINEL.to_string()), span);
        let argument = Expr::new(ExprKind::Int(1_i64.into()), span);
        let argument_id = argument.syntax_id;
        let make = Expr::new(
            ExprKind::MethodCall {
                object: Box::new(root),
                method: "make".to_string(),
                args: vec![argument],
                kwargs: Vec::new(),
            },
            span,
        );
        let chain = Expr::new(
            ExprKind::MethodCall {
                object: Box::new(make),
                method: "brighten".to_string(),
                args: Vec::new(),
                kwargs: Vec::new(),
            },
            span,
        );
        (chain, argument_id)
    }

    /// The spine of a chain, outermost first, and the argument of its
    /// innermost call.
    fn spine(chain: &Expr) -> (Vec<&Expr>, Option<&Expr>) {
        let mut nodes = vec![chain];
        let mut argument = None;
        let mut current = chain;
        while let ExprKind::MethodCall { object, args, .. } = &current.kind {
            argument = args.first().or(argument);
            nodes.push(object);
            current = object;
        }
        (nodes, argument)
    }

    fn syntax_ids(expression: &Expr) -> Vec<SyntaxId> {
        struct Ids(Vec<SyntaxId>);
        impl mojito_ast::visit::MutVisitor for Ids {
            fn visit_expr_mut(&mut self, expr: &mut Expr) {
                self.0.push(expr.syntax_id);
            }
        }
        let mut ids = Ids(Vec::new());
        mojito_ast::visit::walk_expr_mut(&mut ids, &mut expression.clone());
        ids.0
    }

    #[test]
    fn resolved_chain_spine_takes_derived_identities() {
        let (chain, argument_id) = leading_dot_chain();
        let base = ExprKind::Identifier("Color".to_string());
        let resolved = with_contextual_root(&chain, &base);
        let (written, _) = spine(&chain);
        let (rewritten, argument) = spine(&resolved);
        assert_eq!(written.len(), rewritten.len());
        for (written, rewritten) in written.iter().zip(&rewritten) {
            assert_eq!(
                rewritten.syntax_id,
                SyntaxId::derived(written.syntax_id, CONTEXTUAL_RESOLUTION_ORDINAL)
            );
        }
        assert_eq!(
            rewritten.last().map(|root| &root.kind),
            Some(&ExprKind::Identifier("Color".to_string()))
        );
        assert_eq!(
            syntax_ids(&resolved),
            syntax_ids(&with_contextual_root(&chain, &base))
        );
        // The argument is written once and keeps its occurrence.
        assert_eq!(
            argument.map(|argument| argument.syntax_id),
            Some(argument_id)
        );
    }

    #[test]
    fn applied_root_parts_derive_from_the_resolved_root() {
        let (chain, _) = leading_dot_chain();
        let span = (0, 1);
        let applied = named_subscript(
            "Result",
            &[
                ParamArg::Value(Expr::new(ExprKind::Identifier("Int".to_string()), span)),
                ParamArg::Value(Expr::new(ExprKind::Identifier("String".to_string()), span)),
            ],
            span,
        )
        .expect("a two-argument application");
        let resolved = with_contextual_root(&chain, &applied.kind);
        let (written, _) = spine(&chain);
        let (rewritten, _) = spine(&resolved);
        let root = rewritten.last().expect("a resolved root");
        let written_root = written.last().expect("a written root");
        assert_eq!(
            root.syntax_id,
            SyntaxId::derived(written_root.syntax_id, CONTEXTUAL_RESOLUTION_ORDINAL)
        );
        let parts = syntax_ids(root);
        assert!(
            parts[..parts.len() - 1]
                .iter()
                .all(|part| part.derivation().map(|(parent, _)| parent) == Some(root.syntax_id))
        );
        assert_eq!(
            syntax_ids(&resolved),
            syntax_ids(&with_contextual_root(&chain, &applied.kind))
        );
    }

    #[test]
    fn a_chain_without_a_leading_dot_is_cloned_unchanged() {
        let span = (0, 1);
        let chain = Expr::new(
            ExprKind::Member {
                object: Box::new(Expr::new(ExprKind::Identifier("c".to_string()), span)),
                field: "red".to_string(),
            },
            span,
        );
        let base = ExprKind::Identifier("Color".to_string());
        assert_eq!(
            syntax_ids(&with_contextual_root(&chain, &base)),
            syntax_ids(&chain)
        );
    }
}
