//! Lexical scope and binding management for the checker: value/owner scopes,
//! declaration and mutability, callable-origin registration, and nested-def
//! capture-access checks. Extracted from `checker.rs`; see `docs/symbol-map.md`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::pog::DeclExtra;
use mojito_dialect::kgen::types::FuncType;
use mojito_dialect::lit::origin::{owner_origin, self_origin};
use mojito_dialect::lit::signature::PayloadEnvironment;
use mojito_dialect::lit::types::RefType;

/// What a scope binds a name to.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) enum ScopeValue {
    /// A value of one type, a function's among them.
    Value(AstType),
    /// Several functions sharing a name, resolved where it is used.
    Overloads(OverloadSet),
}

impl ScopeValue {
    /// The type of the value the name is bound to; none for an overload set,
    /// which has none.
    pub(super) const fn ty(&self) -> Option<AstType> {
        match self {
            Self::Value(ty) => Some(*ty),
            Self::Overloads(_) => None,
        }
    }

    /// The functions the name is bound to, in declaration order; none when
    /// it is bound to any other value.
    fn functions(&self, ctx: &Context) -> &[AstType] {
        match self {
            Self::Value(ty) if ty.is_function(ctx) => std::slice::from_ref(ty),
            Self::Value(_) => &[],
            Self::Overloads(set) => &set.candidates,
        }
    }
}

/// The candidates a name bound to several functions has, upstream's
/// `OverloadSet` (`lib/MojoParser/OverloadSet.h`): no type of the dialects',
/// since a use of the name selects one.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub(super) struct OverloadSet {
    candidates: Vec<AstType>,
}

/// What an open signature gives each of its arguments, by name, as
/// upstream's `Signatures.cpp` emits each argument at its convention's
/// origin ([`Checker::declare_signature_arguments`]).
#[derive(Default)]
pub(super) struct SignatureArguments {
    /// The mutability an origin rooted at the argument has
    /// ([`signature_argument_mutabilities`]).
    pub(super) mutabilities: HashMap<String, OriginMutSlot>,
    /// The origin binder a `ref[o]` argument's clause names alone, with
    /// its declared `mut`: upstream types the argument as `!lit.ref<T,
    /// o>`, so `origin_of(x)` is `o` in the signature as in the body
    /// ([`Checker::reference_parameter_clause_binder`]).
    pub(super) binders: HashMap<String, ParamKey>,
}

/// A signature's receiver as [`Checker::declare_signature_arguments`]
/// reads it: its convention and its `ref[...]` clause.
pub(super) type SignatureReceiver<'a> = (Option<ArgConvention>, Option<&'a [Expr]>);

/// The stacks a scope has an entry on, and the operations on one entry of
/// them all.
macro_rules! scope_stacks {
    ($($stack:ident: $names:ty,)*) => {
        /// One scope off the stacks: what it declares.
        pub(super) struct HeldScope {
            $($stack: $names,)*
        }

        impl Checker<'_> {
            pub(super) fn push_scope(&mut self) {
                $(self.$stack.push(<$names>::new());)*
            }

            /// Take the innermost scope off the stacks.
            pub(super) fn take_scope(&mut self) -> HeldScope {
                HeldScope {
                    $($stack: self.$stack.pop().unwrap_or_default(),)*
                }
            }

            /// Add what `scope` declares to the innermost scope.
            fn extend_scope(&mut self, scope: HeldScope) {
                $(if let Some(top) = self.$stack.last_mut() {
                    top.extend(scope.$stack);
                })*
            }
        }
    };
}

scope_stacks! {
    scopes: HashMap<String, ScopeValue>,
    mutable_scopes: HashMap<String, bool>,
    owner_scopes: HashMap<String, OwnerId>,
    aggregate_origin_scopes: HashMap<String, Vec<ParamKey>>,
    aggregate_field_origin_scopes: HashMap<String, HashMap<String, Vec<ParamKey>>>,
    storage_origin_demand_scopes: HashMap<String, Vec<(String, ParamKey)>>,
    reference_parameter_scopes: HashMap<String, RefType>,
    callable_origin_scopes: HashMap<String, Vec<CallableOriginSignature>>,
    local_type_aliases: HashMap<String, AstType>,
    local_type_alias_values: HashMap<String, Expr>,
    local_comptime_values: HashMap<String, Expr>,
    local_comptime_parameters: HashMap<String, (usize, ParamKey)>,
    local_comptime_list_types: HashMap<String, AstType>,
    comptime_dtypes: HashMap<String, ParamKey>,
    local_comptime_displays: HashMap<String, comptime_validation::BoundDisplay>,
    compile_time_bindings: HashSet<String>,
}

impl Checker<'_> {
    /// Allocate a stable identity for a source binding's storage (or for a
    /// materialized borrow-source temporary, which has no source name).
    pub(super) fn fresh_owner(&self) -> Result<OwnerId, TypeError> {
        Ok(OwnerId(self.reserve_owners(1)?))
    }

    /// The identity the next `fresh_owner` returns.
    pub(super) const fn peek_owner(&self) -> OwnerId {
        OwnerId(self.next_owner.get())
    }

    /// Allocate `count` consecutive identities and return the first.
    pub(super) fn reserve_owners(&self, count: u32) -> Result<u32, TypeError> {
        let start = self.next_owner.get();
        let end = start.checked_add(count).ok_or_else(|| {
            TypeError::InvariantViolation("checker exhausted binding identities".to_string())
        })?;
        self.next_owner.set(end);
        Ok(start)
    }

    /// Bind `name` in the innermost scope. Repeated function declarations form an
    /// overload set when their call shapes differ; other same-scope repeats remain
    /// redeclarations.
    pub(super) fn declare(&mut self, name: &str, ty: AstType) -> Result<(), TypeError> {
        self.declare_with_mutability(name, ty, true)
    }

    pub(super) fn declare_immutable(&mut self, name: &str, ty: AstType) -> Result<(), TypeError> {
        self.declare_with_mutability(name, ty, false)
    }

    /// Bind a value parameter in its declaration's body: an immutable slot
    /// that nested functions read without an explicit capture.
    pub(super) fn declare_value_parameter(
        &mut self,
        name: &str,
        ty: AstType,
    ) -> Result<(), TypeError> {
        self.declare_immutable(name, ty)?;
        if let Some(owner) = self.lookup_owner(name) {
            self.value_parameter_owners.insert(owner);
        }
        Ok(())
    }

    /// Bind a loop or comprehension target `name` as `plan` declares it. A
    /// target declared `ref`, or one not declared `var` over a `ref`
    /// `__next__` result, binds the element by reference; one neither `var`
    /// nor `ref` over a yielded value owns it immutably, as upstream's bind
    /// pattern does.
    pub(super) fn declare_loop_binder(
        &mut self,
        name: &str,
        plan: &mojito_checked::checked::CheckedIterationBinding,
    ) -> Result<(), TypeError> {
        use mojito_ast::ast::BindingMode;
        use mojito_checked::checked::IterationBindingAction;
        self.declare_with_mutability(name, plan.binding_ty, plan.mutable)?;
        let Some(owner) = self.lookup_owner(name) else {
            return Ok(());
        };
        match (plan.mode, &plan.action) {
            (BindingMode::Var, _) => {}
            (BindingMode::Immutable, IterationBindingAction::BorrowValue) => {
                self.owned_value_binders.insert(owner);
            }
            _ => {
                self.reference_binders.insert(owner);
            }
        }
        if plan.action == mojito_checked::checked::IterationBindingAction::BorrowReference {
            self.ref_bindings.insert(owner);
        }
        Ok(())
    }

    /// Bind `name` as upstream's `ref` declaration binds it: a `!lit.ref`
    /// value of type `reference` whose every use reads through to its
    /// referent ([`Self::ref_binding`]).
    pub(super) fn declare_reference(
        &mut self,
        name: &str,
        reference: &RefType,
        mutable: bool,
    ) -> Result<(), TypeError> {
        let reference = AstType(reference.handle(self.ctx));
        self.declare_with_mutability(name, reference, mutable)?;
        if let Some(owner) = self.lookup_owner(name) {
            self.ref_bindings.insert(owner);
        }
        Ok(())
    }

    /// The reference `name` binds when its declaration is a `ref` binding,
    /// the one binding a read of whose name reads through to its referent;
    /// `None` for every other binding, whatever its type.
    pub(super) fn ref_binding(&self, name: &str) -> Option<RefType> {
        self.lookup_reference_type(name)?
            .dyn_cast::<RefType>(self.ctx)
            .map(|reference| (*reference).clone())
    }

    /// The `!lit.ref` type the `ref` binding `name` has; `None` for every
    /// other binding ([`Self::ref_binding`]).
    fn lookup_reference_type(&self, name: &str) -> Option<AstType> {
        self.lookup_owner(name)
            .filter(|owner| self.ref_bindings.contains(owner))
            .and_then(|_| self.lookup(name))
            .filter(|ty| ty.isa::<RefType>(self.ctx))
    }

    /// The type of what the `ref` binding `name` refers to
    /// ([`Self::ref_binding`]).
    pub(super) fn lookup_referent(&self, name: &str) -> Option<AstType> {
        self.lookup_reference_type(name)?.referent(self.ctx)
    }

    /// Whether `name`'s declaration is a `ref` binding
    /// ([`Self::ref_binding`]).
    pub(super) fn names_ref_binding(&self, name: &str) -> bool {
        self.lookup_reference_type(name).is_some()
    }

    /// Whether `owner`'s declaration is a `ref` binding, for the consumers
    /// that hold a binding's owner after its scope is gone (a capture).
    pub(super) fn owner_binds_reference(&self, owner: OwnerId) -> bool {
        self.ref_bindings.contains(&owner)
    }

    /// Bind every value parameter among `params` at its declared type, a
    /// pack as its visible `ParameterList[T, vs.values]` or `TypeList[Tr,
    /// Ts.values]` binder.
    pub(super) fn declare_value_parameters(
        &mut self,
        params: &TableParams,
    ) -> Result<(), TypeError> {
        let ctx = &*self.ctx;
        let params = params.generator(ctx);
        let values: Vec<_> = (DeclaredParams::new(ctx, &params).params().iter())
            // A pack's list is read through its visible parameter's type.
            .filter(|param| !param.is_pack_list())
            .filter_map(|param| {
                let ty = match param.decl {
                    DeclExtra::Value { .. } => param.input,
                    DeclExtra::Origin { .. } => param.value_type(ctx),
                    DeclExtra::Type { .. } => return None,
                };
                Some((param.pog.name.clone(), AstType(ty)))
            })
            .collect();
        drop(params);
        (values.into_iter()).try_for_each(|(name, ty)| {
            self.declare_value_parameter(name.trim_start_matches('*'), ty)
        })
    }

    /// Resolve a signature inside its own value scope, as upstream's
    /// `Signatures.cpp` emits each type with the earlier arguments in scope:
    /// the receiver (`receiver`, a method's `Self`) is declared first, and
    /// [`Self::param_tys`] declares each parameter as its annotation
    /// resolves, so a later annotation or the result reads it (`y:
    /// type_of(x)`, `-> type_of(self.v)`).
    pub(super) fn in_signature_scope<R>(
        &mut self,
        receiver: Option<AstType>,
        resolve: impl FnOnce(&mut Self) -> Result<R, TypeError>,
    ) -> Result<R, TypeError> {
        self.push_scope();
        self.signature_scopes += 1;
        self.signature_arguments
            .borrow_mut()
            .push(SignatureArguments::default());
        let resolved = receiver
            .map_or(Ok(()), |ty| self.declare_signature_parameter("self", ty))
            .and_then(|()| resolve(self));
        self.signature_arguments.borrow_mut().pop();
        self.signature_scopes -= 1;
        self.pop_scope();
        resolved
    }

    /// Record, in the innermost signature scope, the mutability an origin
    /// rooted at each argument has, as upstream's `Signatures.cpp` emits
    /// each argument at its convention's origin
    /// ([`signature_argument_mutabilities`]), and the binder each `ref[o]`
    /// argument's origin is.
    pub(super) fn declare_signature_arguments(
        &self,
        receiver: Option<SignatureReceiver<'_>>,
        params: &[mojito_ast::ast::FnParam],
    ) {
        let binders: HashMap<_, _> = receiver
            .map(|(convention, clause)| ("self", convention, clause))
            .into_iter()
            .chain(params.iter().map(|param| {
                (
                    param.name.as_str(),
                    param.convention,
                    param.origin.as_deref(),
                )
            }))
            .filter(|(_, convention, _)| *convention == Some(ArgConvention::Ref))
            .filter_map(|(name, _, clause)| {
                self.reference_parameter_clause_binder(clause)
                    .map(|binder| (name.to_string(), binder))
            })
            .collect();
        if let Some(scope) = self.signature_arguments.borrow_mut().last_mut() {
            scope.mutabilities.extend(signature_argument_mutabilities(
                receiver
                    .map(|(convention, _)| ("self", convention))
                    .into_iter()
                    .chain(
                        params
                            .iter()
                            .map(|param| (param.name.as_str(), param.convention)),
                    ),
            ));
            // A `ref[o]` argument is as mutable as `o`.
            scope.mutabilities.extend(
                binders.iter().filter_map(|(name, binder)| {
                    Some((name.clone(), binder.mutability(self.ctx)?))
                }),
            );
            scope.binders.extend(binders);
        }
    }

    /// The binder the `ref[o]` argument `name` of the innermost open
    /// signature names as its origin ([`Self::declare_signature_arguments`]).
    pub(super) fn signature_argument_binder(&self, name: &str) -> Option<ParamKey> {
        self.signature_arguments
            .borrow()
            .last()
            .and_then(|scope| scope.binders.get(name).copied())
    }

    /// `f` run where an origin rooted at an argument named in `arguments`
    /// has the mutability it maps the name to, as in the signature
    /// declaring them ([`Self::declare_signature_arguments`]): a trait
    /// requirement's signature, read at a conformer.
    pub(super) fn with_signature_arguments<R>(
        &self,
        arguments: HashMap<String, OriginMutSlot>,
        f: impl FnOnce() -> R,
    ) -> R {
        self.signature_arguments
            .borrow_mut()
            .push(SignatureArguments {
                mutabilities: arguments,
                binders: HashMap::new(),
            });
        let result = f();
        self.signature_arguments.borrow_mut().pop();
        result
    }

    /// The mutability an origin rooted at the argument `name` has: in a
    /// signature, which binds its arguments with no owner, the one its
    /// convention gives ([`Self::declare_signature_arguments`]); in a
    /// body, its owner's ([`Self::owner_reference_mutability`]).
    pub(super) fn argument_mutability(&self, name: &str) -> Option<OriginMutSlot> {
        self.signature_arguments
            .borrow()
            .last()
            .and_then(|scope| scope.mutabilities.get(name).cloned())
            .or_else(|| {
                self.lookup_owner(name)
                    .map(|owner| self.owner_reference_mutability(owner))
            })
    }

    /// Whether checking is outside every body: in a module statement, a
    /// field type, or a signature, whose scopes no body owns.
    pub(super) const fn outside_bodies(&self) -> bool {
        self.scopes.len() - self.signature_scopes < 2
    }

    /// Bind a signature's parameter `name` at `ty` in the innermost scope:
    /// a typed name with no storage, which only the signature's later
    /// annotations read.
    pub(super) fn declare_signature_parameter(
        &mut self,
        name: &str,
        ty: AstType,
    ) -> Result<(), TypeError> {
        let value = ScopeValue::Value(ty);
        self.scopes
            .last_mut()
            .ok_or_else(|| {
                TypeError::InvariantViolation("checker scope stack is empty".to_string())
            })?
            .insert(name.to_string(), value);
        self.mutable_scopes
            .last_mut()
            .ok_or_else(|| {
                TypeError::InvariantViolation("checker mutability scope stack is empty".to_string())
            })?
            .insert(name.to_string(), false);
        Ok(())
    }

    /// Bind `name` in the innermost scope as another name of the immutable
    /// binding `target` resolves to: a read of either is a read of the one
    /// binding, with its type and its owner.
    pub(super) fn declare_alias(&mut self, name: &str, target: &str) -> Result<(), TypeError> {
        let (Some(value), Some(owner)) = (
            self.lookup_value(target).cloned(),
            self.lookup_owner(target),
        ) else {
            return Err(TypeError::InvariantViolation(format!(
                "alias '{name}' names '{target}', which is not in scope"
            )));
        };
        let scope = self.scopes.last_mut().ok_or_else(|| {
            TypeError::InvariantViolation("checker scope stack is empty".to_string())
        })?;
        if scope.contains_key(name) {
            return Err(TypeError::Redeclaration(name.to_string()));
        }
        scope.insert(name.to_string(), value);
        self.mutable_scopes
            .last_mut()
            .ok_or_else(|| {
                TypeError::InvariantViolation("checker mutability scope stack is empty".to_string())
            })?
            .insert(name.to_string(), false);
        self.owner_scopes
            .last_mut()
            .ok_or_else(|| {
                TypeError::InvariantViolation("checker owner scope stack is empty".to_string())
            })?
            .insert(name.to_string(), owner);
        Ok(())
    }

    pub(super) fn declare_with_mutability(
        &mut self,
        name: &str,
        ty: AstType,
        mutable: bool,
    ) -> Result<(), TypeError> {
        let value = ScopeValue::Value(ty);
        let nested_scope = self.scopes.len() > 1;
        let predeclared = !nested_scope && self.predeclared_constants.remove(name);
        let scope = self.scopes.last_mut().ok_or_else(|| {
            TypeError::InvariantViolation("checker scope stack is empty".to_string())
        })?;
        if let Some(existing) = scope.get_mut(name)
            && !predeclared
        {
            let declared = existing.functions(self.ctx);
            if let ScopeValue::Value(added) = &value
                && added.is_function(self.ctx)
                && !declared.is_empty()
            {
                if nested_scope {
                    return Err(TypeError::Unsupported("overloaded nested def".to_string()));
                }
                if (declared.iter())
                    .any(|candidate| same_callable_signature(self.ctx, *candidate, *added))
                {
                    return Err(TypeError::Redeclaration(name.to_string()));
                }
                let candidates = declared.iter().chain([added]).copied().collect::<Vec<_>>();
                *existing = ScopeValue::Overloads(OverloadSet { candidates });
                return Ok(());
            }
            return Err(TypeError::Redeclaration(name.to_string()));
        }
        scope.insert(name.to_string(), value);
        self.mutable_scopes
            .last_mut()
            .ok_or_else(|| {
                TypeError::InvariantViolation("checker mutability scope stack is empty".to_string())
            })?
            .insert(name.to_string(), mutable);
        // A constant bound ahead of its statement is the one declaration its
        // earlier reads name.
        if predeclared && (self.owner_scopes.last()).is_some_and(|scope| scope.contains_key(name)) {
            return Ok(());
        }
        let owner = self.fresh_owner()?;
        self.owner_scopes
            .last_mut()
            .ok_or_else(|| {
                TypeError::InvariantViolation("checker owner scope stack is empty".to_string())
            })?
            .insert(name.to_string(), owner);
        Ok(())
    }

    /// Set whether the binding `name` in the innermost scope that holds it
    /// may be written: a `case` binding is immutable whatever its subject.
    pub(super) fn set_binding_mutable(&mut self, name: &str, mutable: bool) {
        if let Some(scope) = self
            .mutable_scopes
            .iter_mut()
            .rev()
            .find(|scope| scope.contains_key(name))
        {
            scope.insert(name.to_string(), mutable);
        }
    }

    pub(super) fn pop_scope(&mut self) {
        if let Some(owners) = self.owner_scopes.last() {
            let ids: HashSet<_> = owners.values().copied().collect();
            self.uninitialized
                .borrow_mut()
                .retain(|owner| !ids.contains(owner));
        }
        self.take_scope();
    }

    /// Put the names `scope`, taken off the stacks, declares in the innermost
    /// scope, where one that is already declared is a redefinition.
    pub(super) fn merge_scope(&mut self, scope: HeldScope) -> Result<(), TypeError> {
        let declared = (self.scopes.last()).and_then(|top| {
            scope
                .scopes
                .keys()
                .filter(|name| top.contains_key(*name))
                .min()
        });
        if let Some(name) = declared {
            return Err(TypeError::Redeclaration(name.clone()));
        }
        self.extend_scope(scope);
        Ok(())
    }

    /// Whether the binding `name` resolves to is a compile-time binding of an
    /// enclosing validated body (a `comptime for` variable, a local
    /// `comptime` binding, or a value parameter) — a compile-time constant,
    /// not runtime storage.
    pub(super) fn is_compile_time_binding(&self, name: &str) -> bool {
        match self
            .scopes
            .iter()
            .rposition(|scope| scope.contains_key(name))
        {
            Some(scope) => self
                .compile_time_bindings
                .get(scope)
                .is_some_and(|bindings| bindings.contains(name)),
            None => self
                .installed_binding(name)
                .is_some_and(|(_, binding)| binding.compile_time),
        }
    }

    /// Open a compile-time position, closed when the guard drops.
    pub(super) fn comptime_position(&self) -> ComptimePosition {
        self.comptime_positions
            .set(self.comptime_positions.get() + 1);
        ComptimePosition(std::rc::Rc::clone(&self.comptime_positions))
    }

    /// Open a position whose compile-time expressions are lifted when they
    /// compile to no parameter expression ([`Self::lifted_application`]),
    /// closed when the guard drops.
    pub(super) fn lifting_position(&self) -> ComptimePosition {
        self.lifting_positions.set(self.lifting_positions.get() + 1);
        ComptimePosition(std::rc::Rc::clone(&self.lifting_positions))
    }

    /// Whether a compile-time collection read where the check stands would
    /// cross to runtime: the executable check, outside every compile-time
    /// position. Source validation leaves the crossing to the elaborator.
    pub(super) fn crosses_to_runtime(&self) -> bool {
        self.comptime_positions.get() == 0
    }

    pub(super) fn is_binding_mutable(&self, name: &str) -> bool {
        self.mutable_scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
            .or_else(|| {
                self.installed_binding(name)
                    .map(|(_, binding)| binding.mutable)
            })
            .unwrap_or(true)
    }

    /// The type to declare for an **inferred** binding — `var x = e` (no
    /// annotation) or a var-less `x = e`. A numeric literal materializes to its
    /// default kind (`default_literal`); a value that cannot live in a named
    /// binding is rejected: a closure (`ClosureEscape`, matching `return`/reassign),
    /// a parametric function, which binds none of its parameters, or another
    /// value outside the source language's first-class surface. A
    /// `def(...) thin` value captures nothing, so it binds like any other
    /// value, and a closure's storage is a value of its own struct.
    pub(super) fn inferred_binding_ty(
        &self,
        value_ty: AstType,
        _name: &str,
    ) -> Result<AstType, TypeError> {
        if super::is_unbound_generic_function(self.ctx, value_ty) {
            return Err(super::parametric_runtime_closure(self.printer(), value_ty));
        }
        if value_ty.generic_func(self.ctx).is_some() {
            return Ok(value_ty);
        }
        match value_ty.dyn_cast::<FuncType>(self.ctx) {
            Some(func) if func.metadata.origins.environment == PayloadEnvironment::Thin => {
                Ok(value_ty)
            }
            Some(_) => Err(TypeError::ClosureEscape),
            None => Ok(value_ty.default_literal(self.ctx)),
        }
    }

    /// The type to declare for an unannotated `comptime` binding: its
    /// initializer's type, as upstream's alias has. A float literal, and an
    /// integer literal whose type carries its value, stays the literal
    /// type that materializes at each read; any other value binds as an
    /// inferred binding does.
    pub(super) fn comptime_binding_ty(
        &self,
        value_ty: AstType,
        name: &str,
    ) -> Result<AstType, TypeError> {
        if value_ty.is_numeric_literal(self.ctx) {
            return Ok(value_ty);
        }
        self.inferred_binding_ty(value_ty, name)
    }

    /// Look up `name`, walking outward through the scope chain (lexical lookup).
    /// A package module binding resolves below the module scope. Reading a
    /// module `def` whose overloads have not all bound yet demands it
    /// ([`Self::demand_function`]).
    pub(super) fn lookup(&self, name: &str) -> Option<AstType> {
        self.lookup_value(name)?.ty()
    }

    /// Whether a scope binds `name`, to a value or to an overload set.
    pub(super) fn binds(&self, name: &str) -> bool {
        self.lookup_value(name).is_some()
    }

    /// Whether `name` is bound to a function or to several.
    pub(super) fn names_function(&self, name: &str) -> bool {
        self.lookup_value(name)
            .is_some_and(|value| !value.functions(self.ctx).is_empty())
    }

    /// The functions sharing the name `name`, when it is bound to several.
    pub(super) fn lookup_overloads(&self, name: &str) -> Option<Vec<AstType>> {
        match self.lookup_value(name)? {
            ScopeValue::Overloads(set) => Some(set.candidates.clone()),
            ScopeValue::Value(_) => None,
        }
    }

    /// [`Self::lookup`], answering what the scope binds `name` to, an
    /// overload set among them.
    pub(super) fn lookup_value(&self, name: &str) -> Option<&ScopeValue> {
        if let Some(local) = self
            .scopes
            .iter()
            .skip(1)
            .rev()
            .find_map(|scope| scope.get(name))
        {
            return Some(local);
        }
        if self.shadows_module_binding(name) {
            return None;
        }
        self.demand_function(name);
        self.scopes
            .first()
            .and_then(|module| module.get(name))
            .or_else(|| {
                self.installed_binding(name)
                    .map(|(_, binding)| &binding.value)
            })
    }

    /// Whether a declaration's own compile-time parameter, or a local type
    /// alias, named `name` is in scope, which shadows a module binding.
    pub(super) fn shadows_module_binding(&self, name: &str) -> bool {
        self.lookup_tparam(name).is_some()
            || self
                .param_scopes
                .borrow()
                .values
                .iter()
                .take(self.param_depth())
                .any(|scope| scope.contains_key(name))
    }

    /// Whether `name` is bound inside the module scope, where it shadows a
    /// declaration's own parameter of that name, as a module binding does
    /// not.
    pub(super) fn is_local_binding(&self, name: &str) -> bool {
        self.scopes
            .iter()
            .skip(1)
            .any(|scope| scope.contains_key(name))
    }

    /// The package module binding `name` resolves to below the module
    /// scope, with its owner, resolving its declaration's record on first
    /// lookup.
    pub(super) fn installed_binding(
        &self,
        name: &str,
    ) -> Option<(OwnerId, &interface::ModuleBinding)> {
        let (installed, base) = self.installed.as_ref()?;
        let (ordinal, binding) = installed.binding(self.ctx, name)?;
        Some((OwnerId(base + ordinal), binding))
    }

    /// Whether `owner` is a module `comptime` binding a compile-time
    /// expression may read.
    pub(super) fn is_comptime_binding_owner(&self, owner: OwnerId) -> bool {
        self.comptime_binding_owners.contains(&owner)
            || self
                .installed_owner(owner)
                .is_some_and(|(_, binding)| binding.comptime)
    }

    pub(super) fn register_callable_origins(
        &mut self,
        name: &str,
        signature: CallableOriginSignature,
    ) {
        self.callable_origin_scopes
            .last_mut()
            .expect("checker origin-callable scope stack is not empty")
            .entry(name.to_string())
            .or_default()
            .push(signature);
    }

    pub(super) fn lookup_callable_origins(
        &self,
        name: &str,
    ) -> Option<Vec<CallableOriginSignature>> {
        // The scope that binds `name` answers, so a local or a parameter
        // never reads a same-named module function's signatures.
        match self
            .scopes
            .iter()
            .rposition(|scope| scope.contains_key(name))
        {
            Some(0) if self.shadows_module_binding(name) => None,
            Some(index) => self.callable_origin_scopes.get(index)?.get(name).cloned(),
            None if self.shadows_module_binding(name) => None,
            None => self.installed_binding(name)?.1.callable_origins.clone(),
        }
    }

    /// The scope binding `name`; a package module binding's is the module
    /// scope.
    pub(super) fn binding_scope(&self, name: &str) -> Option<usize> {
        self.scopes
            .iter()
            .rposition(|scope| scope.contains_key(name))
            .or_else(|| self.installed_binding(name).map(|_| 0))
    }

    /// Reject a nested function naming itself from inside its own body — a
    /// call, a value read, or either from a function nested deeper still —
    /// as upstream does: a recursive helper belongs at file scope.
    pub(super) fn reject_nested_self_reference(&self, name: &str) -> Result<(), TypeError> {
        let Some(scope) = self.binding_scope(name) else {
            return Ok(());
        };
        let recursive =
            self.capture_contexts.borrow().iter().any(|policy| {
                !policy.lambda && policy.function_name == name && scope < policy.base
            });
        if recursive {
            return Err(TypeError::Unsupported(format!(
                "recursive reference to nested function '{name}'; define '{name}' at file scope"
            )));
        }
        Ok(())
    }

    /// Whether `name` is a nested `def` that captures nothing, which upstream
    /// promotes to a function: a symbol, never a value a closure captures.
    pub(super) fn names_stateless_closure(&self, name: &str) -> bool {
        self.lookup_owner(name)
            .is_some_and(|owner| self.stateless_closures.contains(&owner))
    }

    pub(super) fn check_capture_access(&self, name: &str, writing: bool) -> Result<(), TypeError> {
        self.reject_nested_self_reference(name)?;
        let contexts = self.capture_contexts.borrow();
        if contexts.is_empty() {
            return Ok(());
        }
        let Some(scope) = self.binding_scope(name) else {
            return Ok(());
        };
        // Module globals are not captures, and neither is a compile-time
        // binding (a literal once elaborated), an enclosing declaration's
        // value parameter, which a nested function reads as its own
        // parameter, or a local alias of an application, which each read
        // materializes. For a value crossing more than one nested-function
        // boundary, every intervening environment must forward it: an inner
        // `{value}` cannot tunnel through a middle `{}`.
        if scope == 0
            || self.is_compile_time_binding(name)
            || self.is_value_parameter(name)
            || self.local_comptime_application(name).is_some()
            || self.names_stateless_closure(name)
        {
            return Ok(());
        }
        for policy in contexts
            .iter()
            .filter(|policy| scope < policy.base && name != policy.function_name)
        {
            let kind = policy.capture_kind(name);
            if let Some(kind) = kind {
                self.check_capture_capability(name, kind)?;
                let binding = self.lookup_owner(name).ok_or_else(|| {
                    TypeError::InvariantViolation(format!(
                        "capture '{name}' lost its checked binding"
                    ))
                })?;
                let ty = self.lookup(name).ok_or_else(|| {
                    TypeError::InvariantViolation(format!(
                        "capture '{name}' lost its checked storage type"
                    ))
                })?;
                let checked = self.checked_capture(name, binding, ty, kind);
                let mut record = self.record_at(policy.declaration.clone());
                let captures = record.captures.get_or_insert_default();
                if !captures.iter().any(|capture| capture.binding == binding) {
                    captures.push(checked);
                }
            }
            match (kind, writing) {
                (Some(mojito_ast::ast::CaptureKind::Mut), _) if self.is_binding_mutable(name) => {}
                (Some(mojito_ast::ast::CaptureKind::Ref), false) => {}
                (Some(mojito_ast::ast::CaptureKind::Ref), true)
                    if self.is_binding_mutable(name) => {}
                // A transferred capture is owned by the closure and retains
                // mutable state across calls. A copied capture is an immutable
                // snapshot in current Mojo.
                (Some(mojito_ast::ast::CaptureKind::Move), _) => {}
                (
                    Some(mojito_ast::ast::CaptureKind::Copy | mojito_ast::ast::CaptureKind::Imm),
                    false,
                ) => {}
                (Some(_), true) | (Some(mojito_ast::ast::CaptureKind::Mut), false) => {
                    return Err(TypeError::ImmutableBinding(name.to_string()));
                }
                (None, _) if policy.lambda => {
                    return Err(TypeError::Unsupported(format!(
                        "could not infer capture convention for '{name}': the lambda's \
                         explicit '{{}}' capture list captures nothing"
                    )));
                }
                (None, _) => {
                    return Err(TypeError::Unsupported(format!(
                        "Could not infer capture convention of the captured value {name}"
                    )));
                }
            }
        }
        Ok(())
    }

    /// How the innermost enclosing nested function captures `name`, when
    /// `name` crosses its boundary: `None` for its own local, a global, a
    /// compile-time binding, or a value parameter, none of which is a
    /// capture.
    pub(super) fn capture_kind(&self, name: &str) -> Option<mojito_ast::ast::CaptureKind> {
        let scope = self.binding_scope(name)?;
        if scope == 0
            || self.is_compile_time_binding(name)
            || self.is_value_parameter(name)
            || self.local_comptime_application(name).is_some()
            || self.names_stateless_closure(name)
        {
            return None;
        }
        let contexts = self.capture_contexts.borrow();
        let policy = contexts.last()?;
        (scope < policy.base && name != policy.function_name)
            .then(|| policy.capture_kind(name))
            .flatten()
    }

    /// Record a name-based call as a capture when an enclosing policy permits
    /// it, without changing the historical rule that synthesized sibling calls
    /// may be reconstructed when no capture policy names them.
    pub(super) fn record_permitted_call_capture(&self, name: &str) {
        let contexts = self.capture_contexts.borrow();
        let Some(scope) = self.binding_scope(name) else {
            return;
        };
        if scope == 0 || self.is_value_parameter(name) || self.names_stateless_closure(name) {
            return;
        }
        let Some(binding) = self.lookup_owner(name) else {
            return;
        };
        let Some(ty) = self.lookup(name) else {
            return;
        };
        for policy in contexts
            .iter()
            .filter(|policy| scope < policy.base && name != policy.function_name)
        {
            let Some(kind) = policy.entries.get(name).copied().or(policy.default) else {
                continue;
            };
            let checked = self.checked_capture(name, binding, ty, kind);
            let mut record = self.record_at(policy.declaration.clone());
            let captures = record.captures.get_or_insert_default();
            if !captures.iter().any(|capture| capture.binding == binding) {
                captures.push(checked);
            }
        }
    }

    pub(super) fn check_capture_capability(
        &self,
        name: &str,
        kind: mojito_ast::ast::CaptureKind,
    ) -> Result<(), TypeError> {
        let Some(ty) = self.lookup(name) else {
            return Ok(());
        };
        let missing = match kind {
            // `{var value}` performs an implicit copy at the nested-function
            // declaration. A merely explicitly Copyable value is therefore not
            // enough; current Mojo requires the stronger marker here.
            mojito_ast::ast::CaptureKind::Copy if !self.is_implicitly_copyable(ty) => {
                Some("ImplicitlyCopyable")
            }
            mojito_ast::ast::CaptureKind::Move if !self.is_movable(ty) => Some("Movable"),
            _ => None,
        };
        if let Some(trait_name) = missing {
            return Err(TypeError::TraitNotSatisfied {
                param: name.to_string(),
                ty: ty.display(self.printer()).to_string(),
                trait_name: trait_name.to_string(),
                reason: Some(format!(
                    "capture convention for '{name}' requires {trait_name}"
                )),
            });
        }
        Ok(())
    }

    /// The place `owner`'s storage is, as mutable as its declaration makes it
    /// ([`Self::owner_reference_mutability`]).
    ///
    /// An owner no scope binds is a temporary's, upstream's anonymous
    /// `lit.var.decl`, whose storage is mutable: an immutable borrow of it is
    /// the borrow's own.
    pub(super) fn owner_place(&self, owner: OwnerId) -> ParamKey {
        let mutability = if self.binding_is_mutable(owner).is_none() {
            OriginMutSlot::Known(true)
        } else {
            self.owner_reference_mutability(owner)
        };
        owner_origin(self.ctx, owner, mutability)
    }

    /// The enclosing method's receiver by its own origin, `origin_of(self)`, as
    /// mutable as its convention makes it ([`Self::argument_mutability`]).
    pub(super) fn receiver_symbol(&self) -> ParamKey {
        let mutability =
            (self.argument_mutability("self")).unwrap_or_else(|| OriginMutSlot::unsolved(self.ctx));
        self_origin(self.ctx, mutability)
    }

    /// The place the enclosing method's receiver occupies, which its
    /// symbolic origin (`origin_of(self)`) names in the body; `None` outside
    /// a body with a bound `self`.
    pub(super) fn receiver_origin(&self) -> Option<ParamKey> {
        self.lookup_owner("self").map(|root| self.owner_place(root))
    }

    /// The storage owner `name` designates. A name bound below the module
    /// scope shadows the module binding of that name, even where the local
    /// binding owns no storage — a signature's parameter, which the
    /// signature's later annotations read (`-> P[origin_of(value)]` beside a
    /// module `def value()`) — so such a name never reaches the module
    /// binding's owner.
    pub(super) fn lookup_owner(&self, name: &str) -> Option<OwnerId> {
        self.owner_scopes
            .iter()
            .skip(1)
            .rev()
            .find_map(|scope| scope.get(name).copied())
            .or_else(|| {
                if self.is_local_binding(name) {
                    return None;
                }
                self.owner_scopes
                    .first()
                    .and_then(|module| module.get(name).copied())
                    .or_else(|| self.installed_binding(name).map(|(owner, _)| owner))
            })
    }

    /// The source name of an owner in scope (the inverse of
    /// [`Self::lookup_owner`]), for diagnostics that spell an origin as
    /// upstream's `origin_of(name)`.
    pub(super) fn owner_name(&self, owner: OwnerId) -> Option<&str> {
        self.owner_scopes
            .iter()
            .rev()
            .find_map(|scope| {
                scope
                    .iter()
                    .find_map(|(name, candidate)| (*candidate == owner).then_some(name.as_str()))
            })
            .or_else(|| self.installed_owner(owner).map(|(name, _)| name))
    }

    pub(super) fn record_statement_binding(&self, statement: &Stmt, name: &str) {
        if let Some(owner) = self.lookup_owner(name) {
            self.record_at(statement.source_span()).statement_binding = Some(owner);
        }
    }

    pub(super) fn owner_is_mutable(&self, owner: OwnerId) -> bool {
        self.binding_is_mutable(owner).unwrap_or(false)
    }

    /// Whether the binding `owner` identifies may be written; `None` for an
    /// owner no scope binds, a materialized temporary's.
    fn binding_is_mutable(&self, owner: OwnerId) -> Option<bool> {
        self.owner_scopes
            .iter()
            .zip(&self.mutable_scopes)
            .rev()
            .find_map(|(owners, mutability)| {
                owners
                    .iter()
                    .find(|(_, id)| **id == owner)
                    .and_then(|(name, _)| mutability.get(name).copied())
            })
            .or_else(|| {
                self.installed_owner(owner)
                    .map(|(_, binding)| binding.mutable)
            })
    }

    /// The outermost scope binding `owner`; a package module binding's is
    /// the module scope.
    pub(super) fn owner_scope(&self, owner: OwnerId) -> Option<usize> {
        self.owner_scopes
            .iter()
            .position(|owners| owners.values().any(|candidate| *candidate == owner))
            .or_else(|| self.installed_owner(owner).map(|_| 0))
    }

    /// Whether `name` binds a value parameter of a declaration in scope:
    /// a compile-time value a nested function reads as its own parameter,
    /// never as a capture.
    pub(super) fn is_value_parameter(&self, name: &str) -> bool {
        self.lookup_owner(name)
            .is_some_and(|owner| self.value_parameter_owners.contains(&owner))
    }

    /// The package module binding owning `owner`, by name.
    fn installed_owner(&self, owner: OwnerId) -> Option<(&str, &interface::ModuleBinding)> {
        let (installed, base) = self.installed.as_ref()?;
        let name = installed.binding_name(owner.0.checked_sub(*base)?)?;
        self.installed_binding(name)
            .filter(|(found, _)| *found == owner)
            .map(|(_, binding)| (name, binding))
    }
}

/// An open compile-time position ([`Checker::comptime_position`]) or
/// lifting position ([`Checker::lifting_position`]).
pub(super) struct ComptimePosition(std::rc::Rc<std::cell::Cell<usize>>);

impl Drop for ComptimePosition {
    fn drop(&mut self) {
        self.0.set(self.0.get().saturating_sub(1));
    }
}

/// The mutability an origin rooted at each argument of a signature has, by
/// name, from each argument's name and convention, the receiver's as
/// `self` ([`convention_mutability`]).
pub(super) fn signature_argument_mutabilities<'a>(
    arguments: impl IntoIterator<Item = (&'a str, Option<ArgConvention>)>,
) -> HashMap<String, OriginMutSlot> {
    arguments
        .into_iter()
        .filter_map(|(name, convention)| {
            convention_mutability(convention).map(|mutability| (name.to_string(), mutability))
        })
        .collect()
}

/// The mutability an origin rooted at an argument of `convention` has in
/// its signature: `True` for a `mut` or owned (`var`, `out`, `deinit`)
/// argument and `False` for a read one. A `ref` argument's is its clause
/// origin's ([`Checker::declare_signature_arguments`]), the `x_is_mut`
/// auto-parameterization declares when the clause names none.
const fn convention_mutability(convention: Option<ArgConvention>) -> Option<OriginMutSlot> {
    match convention {
        Some(ArgConvention::Ref) => None,
        Some(
            ArgConvention::Mut | ArgConvention::Var | ArgConvention::Out | ArgConvention::Deinit,
        ) => Some(OriginMutSlot::Known(true)),
        Some(ArgConvention::Imm) | None => Some(OriginMutSlot::Known(false)),
    }
}
