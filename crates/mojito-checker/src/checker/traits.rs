//! Trait and struct declaration checking, trait conformance (nominal and
//! built-in), type-capability queries (Copyable/Movable/…), and
//! trait-method/associated-member lookup. Extracted from `checker.rs`;
//! see `docs/symbol-map.md`.

use super::decorators::DecoratorSite;
use super::demand::{Demand, DemandDriver};
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use crate::explicit_destroy::Linear;
use mojito_ast::ast::trait_entry_names;
use mojito_ast::lang_items::LangItem;
use mojito_checked::ast_type::AstType;
use mojito_dialect::declaration::{Witness, WitnessTable};
use mojito_dialect::kgen::param::generator::{body_of, same_signature};
use mojito_dialect::kgen::param::type_value::resolve;
use mojito_dialect::kgen::param::{PayloadBinder, PayloadNode};
use mojito_dialect::kgen::pog::DeclExtra;
use mojito_dialect::kgen::types::{
    DeferredType, FuncType, GeneratorType, NeverType, NoneType, ParamListType, ParamType,
    ParamTypeBody, StringType, StructType as LiteralStructType, TargetType, VariantType,
};
use mojito_dialect::kgen::utils::positional_elements;
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::origin::untracked;
use mojito_dialect::lit::types::{RefType, StructType};
use mojito_dialect::mojito::{ComptimeListType, InferType, RuntimePackType, VariadicPackType};
use mojito_dialect::pop::types::{FloatLiteralType, IntLiteralType};
use mojito_dialect::type_facts::replace_abstract_self;
use mojito_dialect::types::PayloadTyArg;
use mojito_symbol::symbol::{OverloadLookup, TRAIT_DISPATCH, qualified_method_symbol};
use mojito_types::conformance::{
    Conformance, LIFECYCLE_TRAITS, StructTraitRule, struct_trait_rule,
};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::TYPE_OF_ALL_TYPES;

/// How a consuming position takes its value: an ownership **move** into new
/// storage (gated on `Movable`), or a **forward** into an owned argument — a
/// `var` or `deinit` parameter or receiver, which upstream passes by address,
/// so a transfer there runs no move and stays legal for a non-Movable
/// (`Movable where False`) value.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ConsumeKind {
    Move,
    Forward,
}

/// A trait value: its canonical trait set, and the bound of the `AnyTrait`
/// metatype it has. The two are equal for a spelled trait; a `comptime`
/// constant's annotation may widen the metatype (`comptime Q:
/// type_of(Movable) = Copyable` has the value `Copyable` and the type
/// `AnyTrait[Movable]`), as upstream types a constant by its annotation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TraitValue {
    pub(super) traits: Vec<String>,
    pub(super) ty: Vec<String>,
}

/// Whether a type conforms to `RegisterPassable`, as a result origin asks
/// it: a register-passed value has no memory a result could borrow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RegisterPassability {
    /// It conforms, under every binding of what it names.
    Proven,
    /// It might conform: a type parameter, an associated or abstract
    /// `Self` type, or a struct whose declared conformance is conditional.
    Possible,
    /// It does not conform.
    Excluded,
}

/// A trait's own defaulted `comptime` requirements, each as the member a
/// conformer that omits it declares: the requirement's annotation over the
/// default, as upstream synthesizes the conformer's witness. A parameterized
/// requirement's default keeps the requirement's parameters and `where`
/// clauses, so the synthesized member is applied as the conformer's own.
pub(super) fn comptime_defaults(members: &[TraitComptime]) -> Vec<StructComptime> {
    members
        .iter()
        .filter_map(|member| {
            (!member.ty.is_sentinel()).then_some(())?;
            Some(StructComptime {
                name: member.name.clone(),
                params: member.params.clone(),
                ty: Some(member.ty.clone()),
                where_clauses: member.where_clauses.clone(),
                value: member.default.clone()?,
            })
        })
        .collect()
}

impl Checker<'_> {
    /// A trait name is valid if it is a built-in, a user trait defined so
    /// far, or a same-module trait predeclared ahead of the struct shells.
    pub(super) fn check_trait_name(&self, name: &str) -> Result<(), TypeError> {
        if COMPILER_TRAITS.contains(&name)
            || name == TYPE_OF_ALL_TYPES
            || self.traits.registered(name)
            || self.predeclared_traits.contains(name)
        {
            Ok(())
        } else {
            Err(TypeError::UnknownTrait(name.to_string()))
        }
    }

    /// The trait names a conformance or refinement list spells, each entry
    /// an expression upstream evaluates to a trait. The linker has turned a
    /// module-qualified entry into its trait's name, so an entry that is
    /// still no name names no trait: a type, or a member no module declares.
    pub(super) fn trait_entries<'e>(&self, entries: &'e [Expr]) -> Result<Vec<&'e str>, TypeError> {
        entries
            .iter()
            .map(|entry| {
                entry
                    .identifier()
                    .ok_or_else(|| self.non_trait_entry_error(entry))
            })
            .collect()
    }

    /// A trait spelled as a stored type (`var x: AnyType`, `case c(Tr)`),
    /// which upstream rejects at the declaration: a stored type is concrete
    /// or a compile-time generic.
    pub(super) fn reject_trait_typed_storage(
        &self,
        annotation: &Expr,
        storage: &'static str,
    ) -> Result<(), TypeError> {
        match &annotation.kind {
            ExprKind::Identifier(name)
                if !self.structs.contains_key(name) && self.check_trait_name(name).is_ok() =>
            {
                Err(TypeError::TraitTypedStorage {
                    storage,
                    trait_name: name.rsplit('$').next().unwrap_or(name).to_string(),
                })
            }
            _ => Ok(()),
        }
    }

    /// The trait value `expr` denotes when it is a trait, a `comptime`
    /// trait constant, or a `&` composition of them (`Copyable & Hashable`,
    /// `MyTr & Hashable`), as upstream evaluates the expression to an
    /// `AnyTrait` value: each trait another one implies is dropped, as
    /// upstream folds a redundant composition. `None` when its leftmost
    /// operand is no trait: upstream's `&` composes traits only over a
    /// trait, and any other left operand's `&` is that value's `__and__`
    /// call (`Int & Copyable`).
    pub(super) fn trait_value(&self, expr: &Expr) -> Option<Result<TraitValue, TypeError>> {
        let names = mojito_ast::ast::trait_conjunction_names(expr)?;
        let leftmost = names.first()?;
        let names_trait = self.check_trait_name(leftmost).is_ok()
            && !self.binds(leftmost)
            && self.value_parameter_in_scope(leftmost).is_none();
        if !names_trait && self.trait_constant(leftmost).is_none() {
            return None;
        }
        Some(self.trait_conjuncts(&names).map(|value| TraitValue {
            traits: self.canonical_trait_set(&value.traits),
            ty: self.canonical_trait_set(&value.ty),
        }))
    }

    /// The traits `conforms_to`'s second argument names (`Copyable`,
    /// `Hashable & MyTr`), each trait constant expanded to the traits it
    /// binds: the conjunction the query decides. `None` when the argument
    /// is no trait name or `&` conjunction of them.
    pub(super) fn conformance_traits(&self, expr: &Expr) -> Option<Result<Vec<String>, TypeError>> {
        let names = mojito_ast::ast::trait_conjunction_names(expr)?;
        Some(self.trait_conjuncts(&names).map(|value| value.traits))
    }

    /// The trait value a `comptime` trait constant in scope binds
    /// (`comptime MyTr = Copyable & Movable`): its traits, beside the bound
    /// of its declared `AnyTrait` metatype. `None` for any other name,
    /// including a symbolic trait-valued binder.
    pub(super) fn trait_constant(&self, name: &str) -> Option<TraitValue> {
        if self.binds(name) {
            return None;
        }
        let reference = self.value_parameter_in_scope(name)?;
        let metatype = self.seam.handle(reference.meta().as_value()?).ok()?;
        let ty = metatype.metatype_traits(self.ctx)?;
        let CtValue::Trait(traits) = reference.as_constant()? else {
            return None;
        };
        Some(TraitValue {
            traits: traits.clone(),
            ty,
        })
    }

    /// Bind `comptime name: annotation = value` at `level` of the innermost
    /// compile-time scope when `value` is a trait value: a constant of the
    /// trait metatype `AnyTrait[...]`, typed by its annotation, which may
    /// widen the value's own (`comptime Q: type_of(Movable) = Copyable`),
    /// as upstream types a `comptime` value. It has no run-time form.
    /// `false` when `value` names no trait.
    pub(super) fn bind_trait_constant(
        &mut self,
        name: &str,
        annotation: Option<&Expr>,
        value: &Expr,
        level: usize,
    ) -> Result<bool, TypeError> {
        let Some(found) = self.trait_value(value) else {
            return Ok(false);
        };
        let found = found?;
        let declared = match annotation {
            None => found.ty,
            Some(annotation) => {
                let expected = self.emit_expr_type(annotation)?;
                expected
                    .metatype_traits(self.ctx)
                    .filter(|declared| self.traits_satisfy(&found.ty, declared))
                    .ok_or_else(|| {
                        let found = AstType::trait_metatype(self.ctx, found.ty.clone());
                        TypeError::MetatypeConversion {
                            found: found.display(self.printer()).to_string(),
                            expected: expected.display(self.printer()).to_string(),
                        }
                    })?
            }
        };
        let metatype = held(self.seam.ty(AstType::trait_metatype(self.ctx, declared)))?;
        let constant = self
            .param_context
            .constant_as(CtValue::Trait(found.traits), &metatype)
            .map_err(super::annotations::param_error)?;
        self.local_comptime_parameters
            .last_mut()
            .ok_or_else(|| {
                TypeError::InvariantViolation("checker scope stack is empty".to_string())
            })?
            .insert(name.to_string(), (level, constant));
        Ok(true)
    }

    /// The canonical trait set of a composition of `names`, as upstream's
    /// `sortAndDeduplicateTraitSymbols` builds it: each trait another one
    /// implies is dropped, the rest appear once, ordered by fully qualified
    /// symbol ascending (`std.format.Writable & std.traits.copyable.Copyable`
    /// displays `Writable & Copyable`).
    pub(super) fn canonical_trait_set<S: AsRef<str>>(&self, names: &[S]) -> Vec<String> {
        let mut keyed: Vec<(Vec<String>, String)> = names
            .iter()
            .map(AsRef::as_ref)
            .filter(|name| {
                !names.iter().any(|other| {
                    other.as_ref() != *name && self.trait_implies(other.as_ref(), name)
                })
            })
            .map(|name| (self.trait_symbol_path(name), name.to_string()))
            .collect();
        keyed.sort_unstable();
        keyed.dedup();
        keyed.into_iter().map(|(_, name)| name).collect()
    }

    /// The conjuncts of a `&` composition of `names`, uncanonicalized: a
    /// trait constant contributes the traits it binds and its metatype's
    /// bound, any other name the trait it must name. A value after a trait
    /// (`Copyable & x`) is the trait metatype's missing `__and__`, as
    /// upstream evaluates the composition.
    fn trait_conjuncts(&self, names: &[&str]) -> Result<TraitValue, TypeError> {
        let mut value = TraitValue {
            traits: Vec::new(),
            ty: Vec::new(),
        };
        for name in names {
            match self.trait_constant(name) {
                Some(constant) => {
                    value.traits.extend(constant.traits);
                    value.ty.extend(constant.ty);
                }
                None if !value.ty.is_empty()
                    && self.check_trait_name(name).is_err()
                    && self.declares(name) =>
                {
                    let composed =
                        AstType::trait_metatype(self.ctx, self.canonical_trait_set(&value.ty));
                    return Err(TypeError::MatchPattern(format!(
                        "'{}' does not implement the '__and__' method",
                        composed.display(self.printer())
                    )));
                }
                None => {
                    self.check_trait_name(name)?;
                    value.traits.push((*name).to_string());
                    value.ty.push((*name).to_string());
                }
            }
        }
        Ok(value)
    }

    /// Whether the trait set `traits` converts to a trait metatype over
    /// `bound`: every trait of `bound` is implied by one of `traits`, as
    /// upstream upcasts `AnyTrait[Derived]` to `AnyTrait[Base]`.
    pub(super) fn traits_satisfy(&self, traits: &[String], bound: &[String]) -> bool {
        bound.iter().all(|required| {
            traits
                .iter()
                .any(|available| self.trait_implies(available, required))
        })
    }

    /// Whether a raw list of `from` converts to a raw list of `to`
    /// (`KGENParamList[Copyable]` to `KGENParamList[AnyType]`): the element
    /// is the same, or `to` is a trait every type of `from` conforms to.
    pub(super) fn param_list_converts(&self, from: AstType, to: AstType) -> bool {
        let ctx = self.ctx;
        let Some((from, to)) = from.param_list_element(ctx).zip(to.param_list_element(ctx)) else {
            return false;
        };
        from.is_equal_canon(ctx, to)
            || (from.trait_type_bound(ctx))
                .zip(to.trait_type_bound(ctx))
                .is_some_and(|(available, required)| self.traits_satisfy(&available, &required))
    }

    /// Upstream names a trait's members only through a conforming type or a
    /// bound, so `Trait.method(x)` is rejected rather than read as a value.
    pub(super) fn reject_direct_trait_member(&self, object: &Expr) -> Result<(), TypeError> {
        match &object.kind {
            ExprKind::Identifier(name)
                if self.traits.contains_key(name)
                    && !self.structs.contains_key(name)
                    && !self.binds(name)
                    && self.lookup_tparam(name).is_none() =>
            {
                Err(TypeError::DirectTraitMemberAccess)
            }
            _ => Ok(()),
        }
    }

    /// Register and check a `trait`: its method requirements (each typed with
    /// `Self` as the abstract conforming type, [`ParamTypeBody::SelfType`]).
    pub(super) fn check_trait(
        &mut self,
        name: &str,
        refines: &[Expr],
        methods: &[mojito_ast::ast::TraitMethod],
        comptime_members: &[TraitComptime],
        module: Option<&str>,
    ) -> Result<(), TypeError> {
        if self.traits.registered(name) || self.structs.contains_key(name) {
            return Err(TypeError::Redeclaration(name.to_string()));
        }
        let refines = self
            .trait_entries(refines)?
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>();
        let refines = refines.as_slice();
        for parent in refines {
            self.check_trait_name(parent)?;
            if COMPILER_TRAITS.contains(&parent.as_str())
                && !self.traits.contains_key(parent)
                && !is_lifecycle_trait(parent)
            {
                return Err(TypeError::Unsupported(format!(
                    "user trait '{name}' cannot refine builtin trait '{parent}' yet"
                )));
            }
        }
        let mut ct_members = HashMap::new();
        let mut ct_constraints = HashMap::new();
        // A compiler-known lifecycle parent declares no member a refinement
        // inherits here; the conformance rules answer it by refinement.
        for parent in refines.iter().filter(|parent| !is_lifecycle_trait(parent)) {
            // A parent this module declares that has not registered is a
            // demand, served before the trait is checked again.
            let inherited = self.traits.get(parent).ok_or_else(|| {
                if self.traits.is_pending(parent) {
                    TypeError::UnknownTrait(parent.clone())
                } else {
                    TypeError::InvariantViolation(format!("trait '{parent}' was not registered"))
                }
            })?;
            for (member, requirement) in &inherited.comptime_members {
                if let Some(existing) = ct_members.get_mut(member) {
                    merge_associated_requirement(self, existing, requirement, member)?;
                } else {
                    ct_members.insert(member.clone(), requirement.clone());
                }
            }
            for (member, constraint) in &inherited.comptime_constraints {
                ct_constraints
                    .entry(member.clone())
                    .or_insert_with(|| constraint.clone());
            }
        }
        for member in comptime_members {
            // The requirement's own binders are open while its annotation
            // resolves (`comptime get[n: Int]: SIMD[DType.int32, n]`).
            let owner = requirement_owner(name, &member.name);
            let params = if member.params.is_empty() {
                TableParams::empty(self.ctx)
            } else {
                self.classify_params(&owner, &member.params)?
            };
            let declared = self.in_param_scope(&params, |checker| {
                if member.ty.is_sentinel() {
                    return Err(TypeError::InvariantViolation(
                        "a trait member's annotation holds no annotation".to_string(),
                    ));
                }
                checker.ct_member_req_from_anno(&member.params, &member.ty)
            })?;
            let (requirement, constraints) = match declared {
                CtMemberReq::Value(result) if !member.params.is_empty() => {
                    let params = self.classify_param_list(&owner, &member.params)?;
                    self.generator_requirement(member, &params, &result)?
                }
                requirement => {
                    let clauses = self.member_clauses(&params, &member.where_clauses)?;
                    (requirement, clauses)
                }
            };
            if let CtMemberReq::Value(declared) = &requirement
                && member.params.is_empty()
                && let Some(default) = &member.default
            {
                self.check_requirement_default(&member.name, default, declared.ty())?;
            }
            if !constraints.is_empty()
                && let Some(previous) =
                    ct_constraints.insert(member.name.clone(), constraints.clone())
            {
                // Implication compares whole declarations, so fold each
                // clause list to one conjunction; the stored list keeps
                // per-clause messages.
                let previous = fold_constraint_conjunction(&previous);
                let declared = fold_constraint_conjunction(&constraints);
                if !self.constraint_implies(&previous, &declared)
                    && !self.constraint_implies(&declared, &previous)
                {
                    return Err(TypeError::Unsupported(format!(
                        "conflicting inherited constraints on associated member '{}'",
                        member.name
                    )));
                }
            }
            if let Some(existing) = ct_members.get_mut(&member.name) {
                merge_associated_requirement(self, existing, &requirement, &member.name)?;
            } else {
                ct_members.insert(member.name.clone(), requirement);
            }
        }
        // Requirement signatures resolve `Self` to the abstract conforming type.
        let abstract_self = self.table_type(Ty::self_type())?;
        let saved_self_ty = self.self_ty.replace(abstract_self);
        let saved_self_decls = self.taken_self_params();
        self.trait_self_comptime.push(ct_members.clone());
        let result = (|| {
            let mut sigs: HashMap<String, Vec<MethodSig>> = HashMap::new();
            let mut default_overloads = Vec::new();
            let mut requirements = Vec::new();
            for parent in refines.iter().filter(|parent| !is_lifecycle_trait(parent)) {
                let inherited = &self.traits[parent].methods;
                for (method, parent_sigs) in inherited {
                    let overloads = sigs.entry(method.clone()).or_default();
                    for sig in parent_sigs {
                        if !overloads.contains(sig) {
                            overloads.push(sig.clone());
                        }
                    }
                }
            }
            for (index, m) in methods.iter().enumerate() {
                super::declarations::check_operator_method(&m.name, true, &m.params)?;
                self.check_decorators(
                    DecoratorSite::TraitMethod {
                        init: m.name == "__init__",
                    },
                    &m.decorators,
                )?;
                if ct_members.contains_key(&m.name) {
                    return Err(TypeError::Redeclaration(m.name.clone()));
                }
                let (sig, member, all_types) = self.requirement_signature(name, m, index)?;
                // A default records its signature and symbol as its
                // trait's member.
                if m.default_body.is_none() {
                    let module = module.map(str::to_string);
                    self.record_method_sites((module.as_ref(), name, index), &all_types, &sig)?;
                    if member != format!("{name}.{}", m.name) {
                        self.declaration_symbols.borrow_mut().insert(
                            mojito_checked::checked::GenericSite::Method {
                                module,
                                declaration: name.to_string(),
                                method: index,
                            },
                            member.clone(),
                        );
                    }
                }
                let overloads = sigs.entry(m.name.clone()).or_default();
                if overloads.iter().any(|existing| {
                    same_method_shape(self.ctx, existing, &sig)
                        && (m.name != "__iter__" || existing.self_convention == sig.self_convention)
                }) {
                    return Err(TypeError::Redeclaration(m.name.clone()));
                }
                if m.default_body.is_some() {
                    default_overloads.push((overloads.len(), member, sig.declared.clone()));
                }
                requirements.push((m.name.clone(), m.params.len(), overloads.len()));
                overloads.push(sig);
            }
            Ok((sigs, default_overloads, requirements))
        })();
        self.trait_self_comptime.pop();
        self.self_ty = saved_self_ty;
        self.self_params = saved_self_decls;
        let shapes = super::trait_defaults::default_shapes(methods);
        let (methods, default_overloads, requirements) = result?;
        let defaults = shapes
            .into_iter()
            .zip(default_overloads)
            .map(|(shape, (overload, member, declared))| {
                shape.at_requirement(overload, member, self.ctx, &declared)
            })
            .collect();
        self.traits.insert(
            name.to_string(),
            TraitInfo {
                refines: refines.to_vec(),
                module: module_symbol_path(module),
                methods,
                comptime_members: ct_members,
                comptime_constraints: ct_constraints,
                comptime_defaults: comptime_defaults(comptime_members),
                defaults,
                requirements,
            },
        );
        Ok(())
    }

    /// Requirement `m` of trait `name`, its `index`-th method, typed, the
    /// member symbol it is named by — `Trait.method`, or, when the trait
    /// overloads the name, the symbol its typed signature spells — and each
    /// declared parameter's type, its collectors' included. An
    /// overload's binders are owned by its declaration-relative owner, so
    /// two overloads whose slots agree still bind distinct parameters, as
    /// [`Self::declared_method_signature`] owns a struct's method's.
    fn requirement_signature(
        &mut self,
        name: &str,
        m: &mojito_ast::ast::TraitMethod,
        index: usize,
    ) -> Result<(MethodSig, String, Vec<Ty>), TypeError> {
        let owner = self.requirement_owner(name, m, index);
        let (sig, all_types) = self.requirement_signature_owned_by(name, m, &owner)?;
        if !self.requirement_overloaded(name, m) {
            return Ok((sig, owner, all_types));
        }
        let symbol = method_lowered_name(
            self.ctx,
            &binder_owner(name),
            &binder_owner(&m.name),
            &sig,
            None,
        );
        Ok((sig, symbol, all_types))
    }

    /// Type the parameter defaults of requirement `m`, the `index`-th
    /// method of trait `trait_name`, against its parameter types at the
    /// trait's method sites, as upstream types a requirement function's
    /// default attributes: in its trait's scope, `Self` the trait's `_Self`
    /// as a trait member reads it, the requirement's own binders in scope. Each default's node then holds
    /// its type and conversion, which a call through the bound leaving the
    /// slot out materializes.
    pub(super) fn check_requirement_defaults(
        &mut self,
        module: Option<&String>,
        (trait_name, index): (&str, usize),
        m: &mojito_ast::ast::TraitMethod,
    ) -> Result<(), TypeError> {
        let owner = self.requirement_owner(trait_name, m, index);
        let declared = self.classify_param_list(&owner, &m.type_params)?;
        let types = (0..m.params.len())
            .map(|param| {
                self.declaration_types
                    .borrow()
                    .get(&mojito_checked::checked::AnnotationSite::MethodParam {
                        module: module.cloned(),
                        declaration: trait_name.to_string(),
                        method: index,
                        param,
                    })
                    .copied()
                    .ok_or_else(|| {
                        TypeError::InvariantViolation(format!(
                            "requirement parameter {param} of '{trait_name}.{}' has no checked type",
                            m.name
                        ))
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let (self_ty, saved_scope) = self.enter_trait_scope(trait_name)?;
        let subject = self.type_handle(&self_ty)?;
        let types: Vec<Ty> = types
            .iter()
            .map(|ty| self.held_type(self.substitute_self(*ty, subject)))
            .collect::<Result<_, TypeError>>()?;
        let saved_site = self
            .method_site
            .replace((module.cloned(), trait_name.to_string()));
        self.push_param_scope(&declared)?;
        self.enclosing_type_params.extend(m.type_params.clone());
        self.enclosing_params = self.joined_params(&self.enclosing_params, &declared);
        let checked = self
            .check_parameter_defaults(&m.params, &types, &declared)
            .and_then(|solves| {
                for (param, solved) in solves.iter().enumerate() {
                    if let Some(solved) = solved {
                        let solved = self.type_handle(solved)?;
                        self.declaration_types.borrow_mut().insert(
                            mojito_checked::checked::AnnotationSite::MethodParamDefault {
                                module: module.cloned(),
                                declaration: trait_name.to_string(),
                                method: index,
                                param,
                            },
                            solved,
                        );
                    }
                }
                Ok(())
            });
        self.pop_param_scope();
        self.method_site = saved_site;
        self.exit_struct_scope(saved_scope);
        checked
    }

    /// Whether requirement `m` of trait `name` shares its name with another
    /// requirement of its parameter count, so its symbol spells its
    /// signature.
    fn requirement_overloaded(&self, name: &str, m: &mojito_ast::ast::TraitMethod) -> bool {
        let source = format!("{}.{}", binder_owner(name), binder_owner(&m.name));
        self.overload_sets
            .method_is_overloaded(&source, m.params.len())
    }

    /// The owner of requirement `m`'s own binders, the `index`-th method of
    /// trait `name`: `Trait.method`, or its declaration's for an overload.
    fn requirement_owner(
        &self,
        name: &str,
        m: &mojito_ast::ast::TraitMethod,
        index: usize,
    ) -> String {
        let source = format!("{}.{}", binder_owner(name), binder_owner(&m.name));
        if self.requirement_overloaded(name, m) {
            mojito_symbol::symbol::declaration_owner(&source, index)
        } else {
            source
        }
    }

    /// Requirement `m` of trait `name` typed with `Self` the abstract
    /// conforming type, its own binders owned by `owner`, and each declared
    /// parameter's type.
    fn requirement_signature_owned_by(
        &mut self,
        name: &str,
        m: &mojito_ast::ast::TraitMethod,
        owner: &str,
    ) -> Result<(MethodSig, Vec<Ty>), TypeError> {
        if m.accesses.is_some() {
            return Err(TypeError::Unsupported(
                "an '__accesses' clause on a trait method is not supported yet".to_string(),
            ));
        }
        let mut declared = self.classify_param_list(owner, &m.type_params)?;
        let regular: Vec<_> = m
            .params
            .iter()
            .enumerate()
            .filter(|(_, param)| param.kind == mojito_ast::ast::ParamKind::Regular)
            .collect();
        let regular_params: Vec<_> = regular.iter().map(|(_, param)| *param).collect();
        // The signature reads an origin binder as a value (`Pointer[T, o]`).
        self.push_param_scope(&declared)?;
        let saved_type_params = self.enclosing_type_params.clone();
        let saved_decls = self.enclosing_params.clone();
        self.enclosing_type_params.extend(m.type_params.clone());
        self.enclosing_params = self.joined_params(&self.enclosing_params, &declared);
        let signature = self.in_signature_scope(Some(&Ty::self_type()), |this| {
            this.declare_signature_arguments(Some((m.self_convention, m.self_origin.as_deref())), &m.params);
            if let Some(annotation) = &m.self_type {
                let ty = this.ty_from_anno(annotation)?;
                if !ty.is_equal_canon(this.ctx, AstType::self_type(this.ctx)) {
                    return Err(TypeError::InvalidReceiver(format!(
                        "'self' argument must have type 'Self' in trait method declaration, but actually has type '{}'",
                        this.spelled_type(ty)
                    )));
                }
            }
            let defaults = m
                .params
                .iter()
                .map(|param| {
                    param.default.as_ref().map(requirement_default)
                })
                .collect::<Vec<_>>();
            let all_types = this.param_tys(&m.params, owner, &mut declared)?;
            let default_solves = regular
                .iter()
                .map(|(index, param)| {
                    param.default.as_ref().and_then(|default| {
                        this.signature_default_solve(
                            (&param.name, default),
                            &all_types[*index],
                            &declared,
                        )
                    })
                })
                .collect::<Vec<_>>();
            let ret = match &m.ret {
                Some(t) => this.table_row(this.emit_expr_type(t)?)?,
                None => this.table_type(Ty::none())?,
            };
            let error = this.table_option(this.declared_error(m.raises, m.raises_type.as_ref())?)?;
            // The pin rejects a requirement's `where` clause.
            if !m.where_clauses.is_empty() {
                return Err(TypeError::Unsupported(
                    "'where' clauses on trait methods are not supported".to_string(),
                ));
            }
            this.check_result_origins(
                m.ret.as_ref(),
                m.ret_reference.as_ref(),
                &m.params,
                &all_types,
                Some((m.self_convention, &Ty::self_type())),
            )?;
            let collectors = Collectors::of(&m.params, m.keyword_only, &all_types);
            if let Some(index) = m
                .params
                .iter()
                .position(|param| param.kind == mojito_ast::ast::ParamKind::KwVariadic)
            {
                this.kwargs_collector_ty(
                    all_types[index].clone(),
                    &format!("trait method '{}.{}' keyword collector", name, m.name),
                )?;
            }
            // The `ref` clauses read the method's value binders
            // (`ref[_, a] self`), in scope only here.
            let clauses = SignatureClauses {
                receiver: m.self_origin.as_ref(),
                params: &m.params,
                result: m.ret_reference.as_ref(),
                declared: &this.enclosing_params,
                struct_params: 0,
            };
            let view_return = this.view_return_origins(
                value_result(m.ret.as_ref(), m.ret_reference.as_ref()),
                &clauses,
                m.self_convention,
            );
            let sig = MethodSig {
                declared,
                availability: Vec::new(),
                has_self: true,
                arguments: this
                    .table_types(regular.iter().map(|(index, _)| all_types[*index].clone()))?,
                names: regular
                    .iter()
                    .map(|(_, param)| param.name.clone())
                    .collect(),
                required: required_mask(&regular_params, collectors.keyword_only)?,
                defaults: regular
                    .iter()
                    .map(|(index, _)| defaults[*index].clone())
                    .collect(),
                default_solves: default_solves
                    .into_iter()
                    .map(|solved| this.table_option(solved))
                    .collect::<Result<_, _>>()?,
                variadic: this.table_option(collectors.variadic)?,
                variadic_index: collectors.variadic_index,
                variadic_convention: collectors.variadic_convention,
                variadic_name: collectors.variadic_name,
                kw_variadic: this.table_option(collectors.kw_variadic)?,
                positional_only: m.positional_only,
                keyword_only: collectors.keyword_only,
                conventions: regular.iter().map(|(_, param)| param.convention).collect(),
                result: ret,
                returns_reference: false,
                implicit_origins: 0,
                raises: error
                    .as_ref()
                    .is_some_and(|ty| !ty.handle().isa::<NeverType>(this.ctx)),
                error,
                self_convention: m.self_convention,
                refined_self: None,
                custom_self: None,
                receiver_ref: None,
                view_return_interior: view_return_interior_tags(
                    value_result(m.ret.as_ref(), m.ret_reference.as_ref()),
                    this,
                ),
                view_return,
                implicit: false,
                synthesized_default: false,
                accesses: mojito_types::origin::AccessContract::default(),
                overload: None,
                generated: false,
            };
            let sig = this.with_reference_types(sig, &clauses, &Ty::self_type())?;
            Ok((sig, all_types))
        });
        self.pop_param_scope();
        self.enclosing_type_params = saved_type_params;
        self.enclosing_params = saved_decls;
        signature
    }

    /// Register a struct and check its method bodies. A generic struct's type
    /// parameters are validated and kept in scope (as `Self.T`) for its fields
    /// and methods; field/method types referring to them name those parameters.
    /// Declared trait conformances are verified once the members are known.
    /// Check a struct declaration completely: shell, member types, method
    /// signatures, then conformance and bodies. `check_program` runs the first
    /// three phases for every top-level struct before the source-order walk,
    /// so this whole-declaration entry serves declarations the walk discovers
    /// without a predeclared shell.
    pub(super) fn check_struct(
        &mut self,
        declaration: &StructDeclaration<'_>,
    ) -> Result<(), TypeError> {
        self.check_struct_shell(declaration)?;
        self.resolve_materialization_target(declaration, true)?;
        self.check_struct_types(declaration)?;
        self.check_struct_method_signatures(declaration)?;
        self.check_struct_completion(declaration)
    }

    /// Register the struct's shell — classified parameters, generated-Tuple
    /// fixed arguments, and declaration-syntax facts — without resolving any
    /// member type. Shells for every top-level struct land before field,
    /// signature, or body resolution, so same-module struct declarations may
    /// reference each other regardless of order.
    pub(super) fn check_struct_shell(
        &mut self,
        declaration: &StructDeclaration<'_>,
    ) -> Result<(), TypeError> {
        let name = declaration.name;
        let type_params = declaration.type_params;
        if self.structs.registered(name) || self.traits.registered(name) {
            return Err(TypeError::Redeclaration(name.to_string()));
        }
        self.trait_entries(declaration.conforms)?;
        // A `union` case's payload is a stored type, which its case's
        // constructor and the case-list members spell.
        for payload in declaration
            .enum_cases
            .into_iter()
            .flatten()
            .flat_map(|case| &case.payload)
        {
            self.reject_trait_typed_storage(payload, "union case payloads")?;
        }
        let params = match self.classify_param_list(name, type_params) {
            Ok(params) => params,
            Err(error) => {
                let Some(without) = self.deferred_defaults(type_params) else {
                    return Err(error);
                };
                let params = self
                    .classify_param_list(name, &without)
                    .map_err(|_| error)?;
                self.shells_awaiting_defaults.push(name.to_string());
                params
            }
        };
        // A default a struct's `@implicit` constructor converts (`scope:
        // StaticString = ""`) converts once the constructor classifies,
        // which a struct declared later in the check has not yet.
        if self.awaits_struct_default(&params)
            && !self
                .shells_awaiting_defaults
                .iter()
                .any(|shell| shell == name)
        {
            self.shells_awaiting_defaults.push(name.to_string());
        }
        self.generic_parameters.borrow_mut().insert(
            mojito_checked::checked::GenericSite::Struct {
                module: declaration.module.clone(),
                declaration: name.to_string(),
            },
            params.handle(),
        );

        let explicit_destroy_message = self
            .check_decorators(
                DecoratorSite::Struct {
                    name,
                    conditional_deinitable: declaration
                        .conformance_conditions
                        .iter()
                        .any(|(entry, _)| entry.identifier() == Some("Deinitable")),
                    fields: declaration.fields.len(),
                },
                declaration.decorators,
            )?
            .explicit_destroy
            .or_else(|| opt_out_reason(declaration.conformance_conditions, "Deinitable"));
        let explicit_destructors = declaration
            .methods
            .iter()
            .filter(|method| {
                method.name != "__deinit__" && method.self_convention == Some(ArgConvention::Deinit)
            })
            .map(|method| (method.name.clone(), method.raises))
            .collect::<HashMap<_, _>>();
        self.structs.insert(
            name.to_string(),
            StructInfo {
                params,
                source_params: type_params.to_vec(),
                module: mojito_module::module::declaring_module_path(
                    name,
                    super::bundled_struct_source(
                        declaration.module.as_deref(),
                        declaration.methods,
                    ),
                ),
                conforms: trait_entry_names(declaration.conforms)
                    .map(str::to_string)
                    .collect(),
                callable_conformance: None,
                callable_target: None,
                witness_tables: Vec::new(),
                conformance_conditions: declaration
                    .conformance_conditions
                    .iter()
                    .filter_map(|(entry, condition)| {
                        Some((
                            entry.identifier()?.to_string(),
                            HeaderCondition::Pending(condition.clone()),
                        ))
                    })
                    .collect(),
                fields: Vec::new().into(),
                declared_field_names: declaration
                    .fields
                    .iter()
                    .map(|field| field.name.clone())
                    .collect(),
                declared_field_types: declaration
                    .fields
                    .iter()
                    .map(|field| field.ty.clone())
                    .collect(),
                declared_member_names: declaration
                    .associated
                    .iter()
                    .map(|member| member.name.clone())
                    .chain(
                        declaration
                            .enum_cases
                            .into_iter()
                            .flatten()
                            .map(|case| case.name.clone()),
                    )
                    .collect(),
                field_origin_arguments: HashMap::new(),
                associated: HashMap::new().into(),
                associated_value_types: HashMap::new().into(),
                associated_spellings: HashMap::new().into(),
                associated_constraints: HashMap::new().into(),
                parameterized_associated: HashMap::new().into(),
                methods: MethodTable::default(),
                fieldwise_init: declaration.fieldwise_init,
                explicit_destroy_message,
                explicit_destructors,
                provided_defaults: Vec::new(),
                materializes_to: None,
            },
        );
        self.compile_header_conditions(name, false)
    }

    /// Compile each pending conditional-conformance condition of struct
    /// `name` with the header's binders open, as upstream resolves a
    /// declaration's conformance list with its signature. A condition that
    /// names a trait or alias not yet registered stays pending, unless
    /// `report` holds, which reports it.
    pub(super) fn compile_header_conditions(
        &mut self,
        name: &str,
        report: bool,
    ) -> Result<(), TypeError> {
        let Some(info) = self.structs.get(name) else {
            return Ok(());
        };
        let pending: Vec<(String, Expr)> = info
            .conformance_conditions
            .iter()
            .filter_map(|(trait_name, condition)| match condition {
                HeaderCondition::Pending(condition) => {
                    Some((trait_name.clone(), condition.clone()))
                }
                HeaderCondition::Compiled(_) => None,
            })
            .collect();
        if pending.is_empty() {
            return Ok(());
        }
        let params = self.argument_params(&info.params);
        for (trait_name, condition) in pending {
            match self.in_param_scope(&params, |this| this.compile_condition(&params, &condition)) {
                Ok(compiled) => {
                    if let Some(info) = self.structs.get_mut(name) {
                        info.conformance_conditions
                            .insert(trait_name, HeaderCondition::Compiled(compiled));
                    }
                }
                Err(error) if report => return Err(error),
                Err(_) => {}
            }
        }
        Ok(())
    }

    /// [`Self::compile_header_conditions`] over every struct `stmts`
    /// declares, once the traits or aliases a pending condition names may
    /// have registered.
    pub(super) fn compile_pending_header_conditions(&mut self, stmts: &[Stmt]) {
        for declaration in stmts.iter().filter_map(struct_declaration) {
            // A condition that still fails is reported when its struct's
            // types resolve.
            let _ = self.compile_header_conditions(declaration.name, false);
        }
    }

    /// The availability of a member struct `name` gains through its
    /// conformance to `trait_name` (an inherited default's wrapper, a
    /// synthesized `copy`): that conformance's header condition, compiled
    /// with the header's binders, or `None` when it holds unconditionally.
    pub(super) fn conformance_availability(
        &mut self,
        name: &str,
        trait_name: &str,
    ) -> Result<Option<GenericConstraint>, TypeError> {
        self.compile_header_conditions(name, true)?;
        self.structs
            .get(name)
            .and_then(|info| info.conformance_conditions.get(trait_name))
            .map(|condition| condition.compiled().cloned())
            .transpose()
    }

    /// Add to each shell registered without its deferred defaults
    /// ([`Self::check_struct_shell`]) the parameters those defaults
    /// complete, now that a call's application selects. A shell whose
    /// default still fails (one naming an alias that waits for the method
    /// signatures) keeps waiting, or reports the failure when `report`
    /// holds.
    pub(super) fn complete_shell_defaults(
        &mut self,
        stmts: &[Stmt],
        driver: &mut DemandDriver<'_>,
        report: bool,
    ) -> Result<(), TypeError> {
        for name in std::mem::take(&mut self.shells_awaiting_defaults) {
            let Some(declaration) = stmts
                .iter()
                .filter_map(struct_declaration)
                .find(|declaration| declaration.name == name)
            else {
                continue;
            };
            // Each shell's defaults are a declaration item: a callable a
            // default applies registers on demand.
            let classified = self.with_demands(driver, None, |this| {
                this.classify_param_list(&name, declaration.type_params)
            });
            let params = match classified {
                Ok(params) => params,
                Err(error) if report => return Err(error),
                Err(_) => {
                    self.shells_awaiting_defaults.push(name);
                    continue;
                }
            };
            if !report && self.awaits_struct_default(&params) {
                self.shells_awaiting_defaults.push(name.clone());
            }
            self.generic_parameters.borrow_mut().insert(
                mojito_checked::checked::GenericSite::Struct {
                    module: declaration.module.clone(),
                    declaration: name.clone(),
                },
                params.handle(),
            );
            if let Some(info) = self.structs.get_mut(&name) {
                info.params = params;
            }
        }
        Ok(())
    }

    /// Enter the member-resolution scope of a shelled struct: its parameters
    /// are in scope as `Self.T` / `Self.n` (type parameters as [`ParamTypeBody::Binder`],
    /// value parameters as residual parameter expressions) and bare `Self` is the
    /// struct type. Returns the `Self` type and the saved outer scope for
    /// `exit_struct_scope`.
    pub(super) fn enter_struct_scope(
        &mut self,
        declaration: &StructDeclaration<'_>,
    ) -> Result<(Ty, SavedStructScope), TypeError> {
        let name = declaration.name;
        let info = self.structs.get(name).ok_or_else(|| {
            TypeError::InvariantViolation(format!(
                "struct '{name}' was not registered before member resolution"
            ))
        })?;
        let params = info.params.clone();
        let self_params = self.argument_params(&params);
        let self_row = self.table_row(info.self_instance(self.ctx, name))?;
        let self_ty = self_row.ty().clone();
        let saved = SavedStructScope {
            type_params: std::mem::replace(
                &mut self.enclosing_type_params,
                declaration.type_params.to_vec(),
            ),
            params: std::mem::replace(&mut self.enclosing_params, params),
            self_params: std::mem::replace(&mut self.self_params, self_params),
            self_ty: self.self_ty.replace(self_row),
            bundled_stdlib: std::mem::replace(
                &mut self.bundled_stdlib_declaration,
                super::is_bundled_stdlib_source(super::bundled_struct_source(
                    declaration.module.as_deref(),
                    declaration.methods,
                )),
            ),
            enum_declaration: std::mem::replace(
                &mut self.enum_declaration,
                declaration.enum_cases.is_some(),
            ),
        };
        Ok((self_ty, saved))
    }

    /// Enter the member scope of trait `name`, as [`Self::enter_struct_scope`]
    /// enters a struct's: its one binder `_Self`
    /// ([`TraitDeclaration::self_binder`](mojito_dialect::declaration::TraitDeclaration::self_binder))
    /// encloses its members, and `Self` is that binder's type. Returns
    /// `Self` and the saved outer scope for `exit_struct_scope`.
    pub(super) fn enter_trait_scope(
        &mut self,
        name: &str,
    ) -> Result<(Ty, SavedStructScope), TypeError> {
        use mojito_dialect::declaration::TraitDeclaration;
        let self_ty = TraitDeclaration::self_type(name);
        let self_row = self.table_type(self_ty.clone())?;
        let binder = mojito_ast::ast::TypeParam {
            name: TraitDeclaration::SELF_BINDER.to_string(),
            bounds: vec![mojito_ast::ast::Expr::from(ExprKind::Identifier(
                name.to_string(),
            ))],
            value_type: None,
            callable_bound: None,
            infer_only: false,
            keyword_only: false,
            default: None,
        };
        let params = self.trait_self_params(name);
        let saved = SavedStructScope {
            type_params: std::mem::replace(&mut self.enclosing_type_params, vec![binder]),
            params: std::mem::replace(&mut self.enclosing_params, params),
            self_params: self.taken_self_params(),
            self_ty: self.self_ty.replace(self_row),
            bundled_stdlib: std::mem::replace(&mut self.bundled_stdlib_declaration, false),
            enum_declaration: std::mem::replace(&mut self.enum_declaration, false),
        };
        Ok((self_ty, saved))
    }

    /// Leave every enclosing struct or trait scope for the module's, as a
    /// module declaration registered on demand is typed; returns the saved
    /// scope for `exit_struct_scope`.
    pub(super) fn leave_struct_scope(&mut self) -> SavedStructScope {
        SavedStructScope {
            type_params: std::mem::take(&mut self.enclosing_type_params),
            params: std::mem::replace(&mut self.enclosing_params, TableParams::empty(self.ctx)),
            self_params: self.taken_self_params(),
            self_ty: self.self_ty.take(),
            bundled_stdlib: std::mem::replace(&mut self.bundled_stdlib_declaration, false),
            enum_declaration: std::mem::replace(&mut self.enum_declaration, false),
        }
    }

    /// The struct parameters in scope, leaving none.
    fn taken_self_params(&mut self) -> TableParams {
        std::mem::replace(&mut self.self_params, TableParams::empty(self.ctx))
    }

    pub(super) fn exit_struct_scope(&mut self, saved: SavedStructScope) {
        self.self_params = saved.self_params;
        self.enclosing_type_params = saved.type_params;
        self.enclosing_params = saved.params;
        self.self_ty = saved.self_ty;
        self.bundled_stdlib_declaration = saved.bundled_stdlib;
        self.enum_declaration = saved.enum_declaration;
    }

    /// Resolve the type each registered struct's `@__nonmaterializable(T)`
    /// names, once the shells and the module aliases it may spell have
    /// registered and before any value of the struct materializes. A target
    /// that does not resolve yet waits for the next pass unless `report`
    /// holds.
    pub(super) fn resolve_materialization_targets(
        &mut self,
        stmts: &[Stmt],
        report: bool,
    ) -> Result<(), TypeError> {
        stmts
            .iter()
            .filter_map(struct_declaration)
            .try_for_each(|declaration| self.resolve_materialization_target(&declaration, report))
    }

    /// Resolve field, associated-member, and callable-conformance types into
    /// the registered shell: its header, then each `comptime` member, then
    /// its fields.
    pub(super) fn check_struct_types(
        &mut self,
        declaration: &StructDeclaration<'_>,
    ) -> Result<(), TypeError> {
        self.check_struct_header(declaration)?;
        let (_, saved) = self.enter_struct_scope(declaration)?;
        let resolved = self.check_struct_members_and_fields(declaration);
        self.exit_struct_scope(saved);
        resolved
    }

    /// Register the header of a shelled struct: its conformance
    /// conditions, its conformance list's validity, and its `where`
    /// clauses, added to its parameters, under which every member and
    /// field registers.
    pub(super) fn check_struct_header(
        &mut self,
        declaration: &StructDeclaration<'_>,
    ) -> Result<(), TypeError> {
        let name = declaration.name;
        self.compile_header_conditions(name, true)?;
        check_opted_out_conformances(declaration)?;
        self.check_repeated_conformances(declaration)?;
        if declaration.where_clauses.is_empty() {
            return Ok(());
        }
        let declared = self.structs.get(name).ok_or_else(|| {
            TypeError::InvariantViolation(format!(
                "struct '{name}' was not registered before applying its where clauses"
            ))
        })?;
        let params = self.argument_params(&declared.params);
        for condition in declaration.where_clauses {
            let constraint =
                self.in_param_scope(&params, |this| this.compile_condition(&params, condition))?;
            if params.is_empty(self.ctx) && declaration.type_params.is_empty() {
                self.validate_declaration_constraint(name, &constraint)?;
            }
            let clause = held(self.seam.clause(&constraint))?;
            let info = self
                .structs
                .get_mut(name)
                .expect("struct existence checked above");
            let mut list = info.params.list(self.ctx);
            if list.declare_clause(self.ctx, clause) {
                info.params = TableParams::of(self.ctx, list);
            }
        }
        let updated = self
            .structs
            .get(name)
            .expect("struct existence checked above")
            .params
            .handle();
        self.generic_parameters.borrow_mut().insert(
            mojito_checked::checked::GenericSite::Struct {
                module: declaration.module.clone(),
                declaration: name.to_string(),
            },
            updated,
        );
        Ok(())
    }

    /// The `comptime` members `declaration` registers, each with whether it
    /// is a conformed trait's default
    /// ([`Self::struct_comptime_members`]).
    pub(super) fn struct_members_of(
        &self,
        declaration: &StructDeclaration<'_>,
    ) -> Vec<(StructComptime, bool)> {
        let conforms = trait_entry_names(declaration.conforms)
            .map(str::to_string)
            .collect::<Vec<_>>();
        self.struct_comptime_members(declaration.associated, &conforms)
    }

    /// Register `comptime` member `member` of `declaration`, whose header
    /// has registered and whose scope is entered, under the struct's
    /// compiled conformance conditions ([`Self::check_struct_member`]).
    pub(super) fn check_struct_member_of(
        &mut self,
        declaration: &StructDeclaration<'_>,
        member: &StructComptime,
        default: bool,
    ) -> Result<(), TypeError> {
        let conditions = self
            .structs
            .get(declaration.name)
            .map_or_else(Vec::new, |info| {
                info.conformance_conditions
                    .iter()
                    .filter_map(|(trait_name, condition)| {
                        Some((trait_name.clone(), condition.compiled().ok()?.clone()))
                    })
                    .collect::<Vec<_>>()
            });
        self.check_struct_member(declaration.name, member, default, &conditions)
    }

    /// Register the typed fields, and the callable conformance, of
    /// `declaration`, whose header has registered and whose scope is
    /// entered. A field's type may read any of the struct's members, which
    /// registers it on demand.
    pub(super) fn check_struct_fields(
        &mut self,
        declaration: &StructDeclaration<'_>,
    ) -> Result<(), TypeError> {
        let (fields, field_origin_arguments, callable_conformance) =
            self.resolve_struct_fields(declaration)?;
        if callable_conformance
            .as_ref()
            .is_some_and(|ty| ty.handle().callable(self.ctx).is_none())
        {
            return Err(TypeError::Unsupported(
                "callable conformance must be a def(...) function type".to_string(),
            ));
        }
        let info = self
            .structs
            .get_mut(declaration.name)
            .expect("struct shell is registered before field resolution");
        info.fields.replace(fields);
        info.field_origin_arguments = field_origin_arguments;
        info.callable_conformance = callable_conformance;
        info.settle_fields();
        Ok(())
    }

    fn resolve_materialization_target(
        &mut self,
        declaration: &StructDeclaration<'_>,
        report: bool,
    ) -> Result<(), TypeError> {
        let Some(target) = super::decorators::nonmaterializable_target(declaration.decorators)
        else {
            return Ok(());
        };
        if self
            .structs
            .get(declaration.name)
            .is_none_or(|info| info.materializes_to.is_some())
        {
            return Ok(());
        }
        match self.denoted_type(target, "@__nonmaterializable") {
            Ok(target) => {
                let target = self.table_row(target)?;
                if let Some(info) = self.structs.get_mut(declaration.name) {
                    info.materializes_to = Some(target);
                }
                Ok(())
            }
            Err(_) if report => Err(self.unknown_decorator("__nonmaterializable")),
            Err(_) => Ok(()),
        }
    }

    /// Register every `comptime` member of `declaration`, in its entered
    /// scope, then its fields.
    fn check_struct_members_and_fields(
        &mut self,
        declaration: &StructDeclaration<'_>,
    ) -> Result<(), TypeError> {
        let mut seen = HashSet::new();
        for (member, default) in self.struct_members_of(declaration) {
            if !seen.insert(member.name.clone()) {
                return Err(TypeError::Redeclaration(member.name));
            }
            self.check_struct_member_of(declaration, &member, default)?;
        }
        self.check_struct_fields(declaration)
    }

    fn resolve_struct_fields(
        &self,
        declaration: &StructDeclaration<'_>,
    ) -> Result<StructFieldTypes, TypeError> {
        let name = declaration.name;
        // Field types resolve with every module struct shell registered, so a
        // field may reference a struct declared later in the module (by-value
        // self-containment is rejected separately at completion); duplicate
        // field names are a redeclaration.
        let mut field_tys: Vec<(String, TableType)> = Vec::new();
        let mut field_origin_arguments = HashMap::new();
        let self_display = self.self_type().map(std::string::ToString::to_string);
        // A generated specialization's annotations rebind checked types, so
        // a nested origin slot they leave unbound is not a concreteness error.
        self.generated_declaration
            .set(declaration.name.contains('$'));
        for (field_index, f) in declaration.fields.iter().enumerate() {
            if field_tys.iter().any(|(n, _)| n == &f.name) {
                return Err(TypeError::Redeclaration(f.name.clone()));
            }
            self.reject_trait_typed_storage(&f.ty, "struct fields")?;
            // A field's `Self.name` resolves declared parameters and (now
            // pre-installed) associated members; a residual miss on `Self`
            // itself still reports an unknown parameter. Field annotations are
            // storage positions: explicit origin slots must be bound — except
            // in compiler-generated specializations (`$`-mangled names),
            // whose annotations reconstruct already-checked types with the
            // origin identity legitimately erased.
            let row = if declaration.name.contains('$') {
                self.emit_expr_type(&f.ty)
            } else {
                self.resolve_storage_annotation(&f.ty, super::StorageStrictness::Full)
            }
            .map_err(|error| match error {
                TypeError::NoSuchAssociatedType {
                    object_type,
                    member,
                } if Some(&object_type) == self_display.as_ref() => {
                    TypeError::UnknownSelfParam(member)
                }
                other => other,
            })?;
            let row = self.table_row(row)?;
            if self.type_contains_unsafe_any_pointer(row.handle()) {
                return Err(TypeError::Unsupported(format!(
                    "field '{}' cannot hide a MutUnsafeAnyOrigin or ImmUnsafeAnyOrigin pointer",
                    f.name
                )));
            }
            super::type_resolution::reject_stored_callable_type(
                self.ctx,
                row.handle(),
                &format!("the type of struct field '{}'", f.name),
            )?;
            // A field typed by a bare struct type parameter needs a
            // `Deinitable`-proving bound, unless the struct itself declares
            // `Deinitable` (conditionally, as `Optional`/`List` do), which
            // discharges the field's destructibility to that declaration.
            // A `Tuple` spreading a pack is `Deinitable` only where every
            // element is, so the pack's bound must prove it too. A callable
            // binder's closure storage destroys as upstream's does.
            if !declaration.name.contains('$')
                && !trait_entry_names(declaration.conforms).any(|tr| tr == "Deinitable")
                && let Some(ty) = self.undestroyable_field_type(row.handle())
            {
                return Err(TypeError::FieldNotDeinitable {
                    field: f.name.clone(),
                    ty,
                });
            }
            self.declaration_types.borrow_mut().insert(
                mojito_checked::checked::AnnotationSite::StructField {
                    module: declaration.module.clone(),
                    declaration: name.to_string(),
                    field: field_index,
                },
                row.handle(),
            );
            if let Some(bindings) =
                self.field_origin_binder_arguments(&f.ty, declaration.associated)
            {
                field_origin_arguments.insert(f.name.clone(), bindings);
            }
            field_tys.push((f.name.clone(), row));
        }
        // A contract with its own `def[...]` binders lowers as a parameter's
        // callable bound does, keeping them, so its `__call__` must declare
        // the same binders.
        let callable_conformance = declaration
            .callable_conformance
            .as_ref()
            .map(|annotation| match &annotation.kind {
                ExprKind::FunctionType(callable) if !callable.type_params.is_empty() => self
                    .lower_anonymous_callable_type(
                        &format!("$callable:{name}"),
                        callable,
                        declaration.type_params,
                    ),
                _ => self.ty_from_anno(annotation),
            })
            .transpose()?
            .map(|contract| self.table_row(contract))
            .transpose()?;
        Ok((field_tys, field_origin_arguments, callable_conformance))
    }

    /// Lower and register every method signature of a shelled struct.
    pub(super) fn check_struct_method_signatures(
        &mut self,
        declaration: &StructDeclaration<'_>,
    ) -> Result<(), TypeError> {
        self.check_struct_method_signatures_among(declaration, &mut DemandDriver::new(&[]))
    }

    /// Marks every method of `declaration`, whose shell has registered,
    /// pending: until its struct registers it, a declaration item reading
    /// it registers it first ([`DemandDriver`]).
    pub(super) fn mark_methods_pending(&mut self, declaration: &StructDeclaration<'_>) {
        let groups = method_groups(declaration);
        if let Some(info) = self.structs.get_mut(declaration.name) {
            info.methods
                .begin_pending(groups.into_iter().map(str::to_string));
        }
    }

    /// [`Self::check_struct_method_signatures`] serving `driver`'s
    /// demands: a signature reading a pending method or module `def`
    /// registers it first, in its own scope, as upstream emits a
    /// declaration on demand.
    pub(super) fn check_struct_method_signatures_among(
        &mut self,
        declaration: &StructDeclaration<'_>,
        driver: &mut DemandDriver<'_>,
    ) -> Result<(), TypeError> {
        let name = declaration.name;
        self.enter_struct_scope(declaration)
            .and_then(|(_, saved)| {
                let result = self.register_struct_method_signatures(declaration, driver);
                self.exit_struct_scope(saved);
                result
            })?;
        // `@fieldwise_init` and a hand-written `__init__` both define a
        // constructor; having both is a conflict (the decorator *generates*
        // `__init__`).
        if declaration.fieldwise_init
            && self
                .structs
                .get(name)
                .is_some_and(|i| i.methods.contains_key("__init__"))
        {
            return Err(TypeError::ConflictingConstructor(name.to_string()));
        }
        Ok(())
    }

    /// Registers method `group` of struct `owner`, which a declaration
    /// item demanded, in `owner`'s own struct scope when it is not
    /// `current`. Its registration's error is the error, as at the pin.
    pub(super) fn serve_method_group(
        &mut self,
        driver: &mut DemandDriver<'_>,
        current: Option<&StructDeclaration<'_>>,
        owner: &str,
        group: &str,
    ) -> Result<(), TypeError> {
        let found;
        let declaration = if let Some(current) = current.filter(|current| current.name == owner) {
            current
        } else {
            // A struct the driver does not serve registers its own methods.
            let Some(declaration) = driver.struct_declaration(owner) else {
                if let Some(info) = self.structs.get_mut(owner) {
                    info.methods.settle(group);
                }
                return Ok(());
            };
            found = declaration;
            &found
        };
        if current.is_some_and(|current| current.name == owner) {
            self.resolve_method_group(declaration, group, driver)
        } else {
            self.enter_struct_scope(declaration).and_then(|(_, saved)| {
                let generated = self.generated_declaration.replace(owner.contains('$'));
                let resolved = self.resolve_method_group(declaration, group, driver);
                self.generated_declaration.set(generated);
                self.exit_struct_scope(saved);
                resolved
            })
        }
    }

    /// Registers every method signature of struct `declaration` in upstream's
    /// demand order: each name's overloads in source order, but a name a
    /// signature reads before its struct has registered it first, whatever
    /// its position ([`MethodTable`]). A name an earlier demand registered
    /// stays registered.
    fn register_struct_method_signatures(
        &mut self,
        declaration: &StructDeclaration<'_>,
        driver: &mut DemandDriver<'_>,
    ) -> Result<(), TypeError> {
        let name = declaration.name;
        self.generated_declaration.set(name.contains('$'));
        let groups = method_groups(declaration);
        let table = self.declared_methods_mut(name)?;
        let unregistered: Vec<String> = groups
            .iter()
            .filter(|group| !table.registered(group))
            .map(|group| (*group).to_string())
            .collect();
        table.begin_pending(unregistered);
        let registered = groups
            .iter()
            .try_for_each(|group| self.resolve_method_group(declaration, group, driver));
        self.declared_methods_mut(name)?.settle_all();
        registered?;
        self.register_default_wrappers(declaration)
    }

    /// The method table of registered struct `name`.
    fn declared_methods_mut(&mut self, name: &str) -> Result<&mut MethodTable, TypeError> {
        self.structs
            .get_mut(name)
            .map(|info| &mut info.methods)
            .ok_or_else(|| {
                TypeError::InvariantViolation(format!("struct '{name}' was not registered"))
            })
    }

    /// Registers every overload of method `group` of struct `declaration`,
    /// in source order, unless an earlier demand already has or its
    /// registration is under way.
    fn resolve_method_group(
        &mut self,
        declaration: &StructDeclaration<'_>,
        group: &str,
        driver: &mut DemandDriver<'_>,
    ) -> Result<(), TypeError> {
        if !self
            .declared_methods_mut(declaration.name)?
            .is_pending(group)
            || !driver.begin(Demand::Methods {
                owner: declaration.name.to_string(),
                group: group.to_string(),
            })
        {
            return Ok(());
        }
        let registered = declaration
            .methods
            .iter()
            .enumerate()
            .filter(|(_, m)| lifecycle_method_name(m) == group)
            .try_for_each(|(method_index, m)| {
                self.register_method_signature(declaration, method_index, m, driver)
            });
        driver.end();
        registered?;
        self.declared_methods_mut(declaration.name)?.settle(group);
        Ok(())
    }

    /// Types and registers method `m`, the `method_index`-th of struct
    /// `declaration`, serving the demands its typing records
    /// ([`Self::with_demands`]).
    fn register_method_signature(
        &mut self,
        declaration: &StructDeclaration<'_>,
        method_index: usize,
        m: &Method,
        driver: &mut DemandDriver<'_>,
    ) -> Result<(), TypeError> {
        let name = declaration.name;
        let method_name = lifecycle_method_name(m);
        let (all_types, sig) = self.with_demands(driver, Some(declaration), |this| {
            this.declared_method_signature(declaration, method_index, m)
        })?;
        self.with_demands(driver, Some(declaration), |this| {
            this.record_method_sites(
                (declaration.module.as_ref(), name, method_index),
                &all_types,
                &sig,
            )
        })?;
        let ctx = self.ctx;
        let overloads = self
            .declared_methods_mut(name)?
            .entry(method_name.to_string())
            .or_default();
        if let Some(existing) = overloads.iter().find(|existing| {
            same_method_shape(ctx, existing, &sig)
                && existing.has_self == sig.has_self
                && existing.custom_self == sig.custom_self
                && (!mojito_symbol::symbol::receiver_overloaded_method(method_name)
                    || existing.self_convention == sig.self_convention)
        }) {
            // Initializers differing only in their refined result type
            // overload on it, which the pin rejects in its own words.
            return Err(if existing.refined_self == sig.refined_self {
                TypeError::Redeclaration(method_name.to_string())
            } else {
                TypeError::InvalidReceiver(format!(
                    "redefinition of function '{method_name}', cannot overload on return type"
                ))
            });
        }
        overloads.push(sig);
        Ok(())
    }

    /// Record the `method_index`-th member of declaration `name` (a struct,
    /// or a trait whose default it is) at its checked sites: its declared
    /// parameter list, each parameter's type `all_types`, its result and
    /// effect, and a receiver typed other than `Self`.
    pub(super) fn record_method_sites(
        &self,
        (module, name, method_index): (Option<&String>, &str, usize),
        all_types: &[Ty],
        sig: &MethodSig,
    ) -> Result<(), TypeError> {
        use mojito_checked::checked::{AnnotationSite, DeclarationEffect, GenericSite};
        self.generic_parameters.borrow_mut().insert(
            GenericSite::Method {
                module: module.cloned(),
                declaration: name.to_string(),
                method: method_index,
            },
            sig.declared.handle(),
        );
        let mut types = self.declaration_types.borrow_mut();
        for (param, ty) in all_types.iter().enumerate() {
            types.insert(
                AnnotationSite::MethodParam {
                    module: module.cloned(),
                    declaration: name.to_string(),
                    method: method_index,
                    param,
                },
                self.type_handle(ty)?,
            );
        }
        let result = AnnotationSite::MethodReturn {
            module: module.cloned(),
            declaration: name.to_string(),
            method: method_index,
        };
        types.insert(result.clone(), sig.result_handle(self.ctx));
        // A custom receiver and a refined `out self` are exclusive: only an
        // `out self` refines, and only a non-`out` one is custom.
        if let Some(receiver) = sig.custom_self.as_ref().or(sig.refined_self.as_ref()) {
            types.insert(
                AnnotationSite::MethodReceiver {
                    module: module.cloned(),
                    declaration: name.to_string(),
                    method: method_index,
                },
                receiver.handle(),
            );
        }
        self.declaration_effects.borrow_mut().insert(
            result,
            DeclarationEffect {
                raises: sig.raises,
                error: sig
                    .error
                    .clone()
                    .filter(|_| sig.raises)
                    .map(|error| error.handle()),
                ref_result: sig.ref_result(self.ctx),
                availability: sig.availability.clone(),
                ref_arguments: DeclarationEffect::ref_arguments(sig.addresses(self.ctx)),
                implicit_origins: sig.implicit_origins,
            },
        );
        Ok(())
    }

    /// Member `sig`, each of its types a value's, declared where `Self` is
    /// `self_ty`, with the arguments it takes by address and its `ref` result
    /// typed as its `clauses` say ([`Self::reference_types`]).
    pub(super) fn with_reference_types(
        &self,
        sig: MethodSig,
        clauses: &SignatureClauses<'_>,
        self_ty: &Ty,
    ) -> Result<MethodSig, TypeError> {
        let implicit = self.method_implicit_origins(&sig, self_ty)?;
        let referents: Vec<AstType> = sig.arguments.iter().map(TableType::handle).collect();
        let types = super::origins::ReferentTypes {
            receiver: (sig.has_self).then(|| (sig.self_convention, AstType::self_type(self.ctx))),
            regular: &referents,
            result: sig.result.handle(),
        };
        let references = self.reference_types(clauses, &types, &implicit)?;
        sig.typed_over(&self.seam, references)
    }

    /// Member `sig` as one declared where `Self` is `self_ty`: which of its
    /// arguments it takes by address follows from their types there.
    pub(super) fn redeclared_at(
        &self,
        sig: &MethodSig,
        self_ty: &Ty,
    ) -> Result<MethodSig, TypeError> {
        let implicit = self.method_implicit_origins(sig, self_ty)?;
        let references = implicit.redeclared(&self.seam, sig, self.type_handle(self_ty)?)?;
        (sig.clone().by_value(self.ctx)?).typed_over(&self.seam, references)
    }

    /// The implicit origins of member `sig` declared where `Self` is
    /// `self_ty`.
    fn method_implicit_origins(
        &self,
        sig: &MethodSig,
        self_ty: &Ty,
    ) -> Result<super::origins::ImplicitOrigins, TypeError> {
        let own = self.type_handle(self_ty)?;
        let receiver_ty = sig.custom_self.as_ref().map_or(own, TableType::handle);
        let arguments = (sig.param_handles(self.ctx).into_iter())
            .map(|ty| AstType(replace_abstract_self(self.ctx, ty.0, own.0)));
        Ok(self.implicit_origins(
            sig.has_self.then_some((sig.self_convention, receiver_ty)),
            sig.conventions.iter().copied().zip(arguments),
            sig.variadic_index.filter(|_| sig.variadic.is_some()),
        ))
    }

    /// Method `m`'s parameter types and signature, the `method_index`-th of
    /// struct `declaration`, typed once under its binder owner
    /// ([`Self::method_binder_owner`]): an overloaded one's symbol is
    /// spelled from its typed signature, the key a call to it spells.
    fn declared_method_signature(
        &mut self,
        declaration: &StructDeclaration<'_>,
        method_index: usize,
        m: &Method,
    ) -> Result<(Vec<Ty>, MethodSig), TypeError> {
        let name = declaration.name;
        let method_name = lifecycle_method_name(m);
        let owner = self.method_binder_owner(name, method_index, m);
        let (all_types, mut sig) = self.method_signature_owned_by(declaration, m, &owner)?;
        if !self
            .overload_sets
            .method_is_overloaded(&format!("{name}.{method_name}"), m.params.len())
        {
            return Ok((all_types, sig));
        }
        let site = mojito_checked::checked::GenericSite::Method {
            module: declaration.module.clone(),
            declaration: name.to_string(),
            method: method_index,
        };
        // A clone's own symbol is spelled from its own signature.
        let symbol = self.method_symbol(name, method_name, &sig);
        sig.overload = mojito_symbol::symbol::overload_qualifier(&symbol).map(str::to_string);
        self.publish_method_symbol(declaration, method_index, m, &symbol);
        self.declaration_symbols.borrow_mut().insert(site, symbol);
        Ok((all_types, sig))
    }

    /// Method `m`'s parameter types and signature, a method of struct
    /// `declaration`, its own binders owned by `owner`, its availability
    /// compiled once, at its emission.
    fn method_signature_owned_by(
        &mut self,
        declaration: &StructDeclaration<'_>,
        m: &Method,
        owner: &str,
    ) -> Result<(Vec<Ty>, MethodSig), TypeError> {
        let name = declaration.name;
        let method_params = self.classify_param_list_after(
            owner,
            &m.type_params,
            self.enclosing_type_params.len(),
        )?;
        // The signature reads an origin binder as a value (`where o.mut`).
        self.push_param_scope(&method_params)?;
        let saved_method_type_params = self.enclosing_type_params.clone();
        let saved_method_params = self.enclosing_params.clone();
        let saved_struct_count = self
            .enclosing_struct_type_params
            .replace(saved_method_type_params.len());
        self.enclosing_type_params.extend(m.type_params.clone());
        self.enclosing_params = self.joined_params(&self.enclosing_params, &method_params);
        // The method's own `where` clause refines its signature exactly as
        // it refines its body: a conditionally available method may name
        // types its receiver's bare bounds do not admit.
        let signature = self.compiled_method_signature(name, m, (owner, method_params));
        self.enclosing_type_params = saved_method_type_params;
        self.enclosing_params = saved_method_params;
        self.enclosing_struct_type_params.set(saved_struct_count);
        self.pop_param_scope();
        signature
    }

    /// [`Self::method_signature_owned_by`]'s signature, its own binders
    /// `method_params` owned by `owner`, with its `where` clauses and gate
    /// compiled here: those reading none of its arguments before its
    /// parameter types resolve, their facts assumed, and the rest in its
    /// signature scope.
    pub(super) fn compiled_method_signature(
        &mut self,
        name: &str,
        m: &Method,
        (owner, method_params): (&str, TableParams),
    ) -> Result<(Vec<Ty>, MethodSig), TypeError> {
        self.method_gate(name, m)
            .and_then(|gate| self.method_clauses(m, false).map(|free| (free, gate)))
            .and_then(|(free, gate)| {
                let mut facts = Vec::new();
                for clause in free.iter().map(|(_, clause)| clause).chain(&gate) {
                    self.guaranteed_facts(clause, &mut facts);
                }
                self.push_assumptions(facts);
                let receiver = self.signature_receiver(m)?;
                let signature = self.in_signature_scope(receiver.as_ref(), |this| {
                    this.declare_signature_arguments(
                        m.has_self
                            .then_some((m.self_convention, m.self_origin.as_deref())),
                        &m.params,
                    );
                    let mut method_params = method_params;
                    let all_types = this.param_tys(&m.params, owner, &mut method_params)?;
                    let mut clauses = free;
                    clauses.extend(this.method_clauses(m, true)?);
                    clauses.sort_by_key(|(index, _)| *index);
                    let availability = clauses
                        .into_iter()
                        .map(|(_, clause)| clause)
                        .chain(gate)
                        .collect();
                    let sig = this.method_sig(m, method_params, &all_types, availability)?;
                    this.check_method_result_origins(name, m, &all_types, receiver.as_ref())?;
                    Ok((all_types, sig))
                });
                self.pop_assumptions();
                signature
            })
    }

    /// The result-origin check of method `m` of struct `name`, over its
    /// parameter types `all_types` and its typed `receiver`, which a
    /// compiler-generated (`$`-named) declaration skips.
    fn check_method_result_origins(
        &self,
        name: &str,
        m: &Method,
        all_types: &[Ty],
        receiver: Option<&Ty>,
    ) -> Result<(), TypeError> {
        if name.contains('$') || m.name.contains('$') {
            return Ok(());
        }
        self.check_result_origins(
            m.ret.as_ref(),
            m.ret_reference.as_ref(),
            &m.params,
            all_types,
            receiver.map(|ty| (m.self_convention, ty)),
        )
    }

    /// Verify declared conformances, select the callable target, and check
    /// method bodies — the source-order completion phase of a struct whose
    /// shell, member types, and method signatures are already registered.
    pub(super) fn check_struct_completion(
        &mut self,
        declaration: &StructDeclaration<'_>,
    ) -> Result<(), TypeError> {
        for tr in self.trait_entries(declaration.conforms)? {
            self.check_trait_name(tr)?;
        }
        if mojito_ast::ast::is_transparent_wrapper(declaration.decorators)
            && !self.declares_register_passable(declaration)
        {
            return Err(TypeError::InvalidDecorator(
                "@__transparent_wrapper is only valid on structs that unconditionally conform \
                 to 'RegisterPassable'"
                    .to_string(),
            ));
        }
        self.reject_value_field_self_containment(declaration.name)?;
        let (self_ty, saved) = self.enter_struct_scope(declaration)?;
        let result = self.verify_conformance_and_bodies(declaration, &self_ty);
        self.exit_struct_scope(saved);
        result
    }

    /// Whether `declaration` declares `RegisterPassable` with no
    /// condition, directly or through a refining trait.
    fn declares_register_passable(&self, declaration: &StructDeclaration<'_>) -> bool {
        trait_entry_names(declaration.conforms).any(|declared| {
            self.is_or_refines(declared, LangItem::RegisterPassable)
                && !declaration
                    .conformance_conditions
                    .iter()
                    .any(|(condition, _)| condition.identifier() == Some(declared))
        })
    }

    fn verify_conformance_and_bodies(
        &mut self,
        declaration: &StructDeclaration<'_>,
        self_ty: &Ty,
    ) -> Result<(), TypeError> {
        let name = declaration.name;
        let methods = declaration.methods;
        // Verify each declared conformance now that the method signatures
        // exist, recording each one's witness table. A conformance opted
        // out with `not` (its condition `False`) has no requirements to
        // meet, as upstream's never-satisfied conformance.
        let conforms = trait_entry_names(declaration.conforms)
            .filter(|tr| {
                !declaration
                    .conformance_conditions
                    .iter()
                    .any(|(opted, condition)| {
                        opted.identifier() == Some(*tr) && condition.is_never_condition()
                    })
            })
            .map(str::to_string)
            .collect::<Vec<_>>();
        if let Some(cases) = declaration.enum_cases {
            self.check_enum_payload_conformances(name, cases, &conforms)?;
        }
        let mut witness_tables = Vec::new();
        for tr in &conforms {
            witness_tables.extend(self.verify_conformance(name, tr, self_ty)?);
        }
        witness_tables.extend(self.copyable_witness_table(name, &conforms)?);
        witness_tables.sort_by(|left: &WitnessTable, right| left.trait_name.cmp(&right.trait_name));
        witness_tables.dedup_by(|left, right| left.trait_name == right.trait_name);
        if let Some(info) = self.structs.get_mut(name) {
            info.witness_tables = witness_tables;
        }
        if let Some(expected) = self
            .structs
            .get(name)
            .and_then(|info| info.callable_conformance.clone())
        {
            let contract = expected.handle().display(self.printer()).to_string();
            let Some(call_methods) = self
                .structs
                .get(name)
                .and_then(|info| info.methods.get("__call__"))
            else {
                return Err(TypeError::MissingTraitMethod {
                    struct_name: name.to_string(),
                    trait_name: contract,
                    method: "__call__".to_string(),
                });
            };
            // The contract's method type is `def(Self, ...) thin` with a
            // read receiver, so a `mut`, `ref`, or `var self` `__call__`
            // never matches it.
            let mut matching = Vec::new();
            for method in call_methods {
                let reads_receiver = matches!(
                    method.self_convention,
                    None | Some(mojito_ast::ast::ArgConvention::Imm)
                );
                if method.has_self
                    && reads_receiver
                    && self.call_method_matches_contract(method, expected.handle())?
                {
                    matching.push(method);
                }
            }
            let [selected] = matching.as_slice() else {
                return Err(TypeError::TraitMethodMismatch {
                    struct_name: name.to_string(),
                    trait_name: contract,
                    method: "__call__".to_string(),
                });
            };
            let target = if call_methods.len() == 1 {
                format!("{name}.__call__")
            } else {
                self.method_symbol(name, "__call__", selected)
            };
            // The function type is a trait whose one requirement is
            // `__call__`, so the conformance records its witness table as a
            // declared trait's does.
            let info = self
                .structs
                .get_mut(name)
                .expect("callable struct remains registered");
            if let Some(requirement) =
                mojito_symbol::symbol::callable_requirement_target(expected.ty())
            {
                info.witness_tables.push(WitnessTable {
                    trait_name: contract,
                    witnesses: vec![Witness {
                        requirement,
                        member: target.clone(),
                    }],
                });
                info.witness_tables
                    .sort_by(|left, right| left.trait_name.cmp(&right.trait_name));
            }
            info.callable_target = Some(target);
        }
        // Method bodies, each with `self` bound to this struct at its own type
        // parameters (so `self.field` is a type parameter inside a generic struct).
        let mut overload_indices = HashMap::<String, usize>::new();
        for (method_index, m) in methods.iter().enumerate() {
            let method_name = lifecycle_method_name(m).to_string();
            let overload_index = *overload_indices.entry(method_name.clone()).or_default();
            *overload_indices
                .get_mut(&method_name)
                .expect("inserted above") += 1;
            self.check_method(
                self_ty,
                m,
                declaration.module.clone().as_ref(),
                name,
                method_index,
                overload_index,
            )?;
        }
        Ok(())
    }

    /// With every module struct shell registered before field resolution, a
    /// struct may reference itself — or a mutual peer — in a field type, but
    /// only behind reference or pointer indirection: a by-value field cycle
    /// has no finite layout. Runs at completion, when every module struct's
    /// fields are resolved.
    fn reject_value_field_self_containment(&self, name: &str) -> Result<(), TypeError> {
        fn visit_struct(
            checker: &Checker,
            root: &str,
            current: AstType,
            visiting: &mut HashSet<String>,
        ) -> Result<(), TypeError> {
            let Some(applied) = current.non_pointer_struct(checker.ctx) else {
                return Ok(());
            };
            let current_name = applied.symbol.as_str();
            if current_name == root {
                return Err(TypeError::Unsupported(format!(
                    "struct '{root}' cannot contain itself by value; use reference or pointer indirection"
                )));
            }
            if !visiting.insert(current_name.to_string()) {
                return Ok(());
            }
            let Some(info) = checker.structs.get(current_name) else {
                return Ok(());
            };
            let arguments = held(checker.seam.arguments(&applied.args))?;
            let params = info.params.generator(checker.ctx);
            let params = DeclaredParams::new(checker.ctx, &params);
            let subst = SolvedTypes::of_instance(&checker.seam, &params, &arguments)?;
            for (_, field_ty) in &info.fields {
                let field_ty = subst.rebound_type(checker.ctx, field_ty.handle());
                visit_field(checker, root, field_ty, visiting)?;
            }
            Ok(())
        }
        fn visit_field(
            checker: &Checker,
            root: &str,
            ty: AstType,
            visiting: &mut HashSet<String>,
        ) -> Result<(), TypeError> {
            // A reference or pointer breaks the by-value containment chain.
            if ty.isa::<RefType>(checker.ctx) || ty.is_pointer(checker.ctx) {
                return Ok(());
            }
            visit_struct(checker, root, ty, visiting)
        }
        let Some(info) = self.structs.get(name) else {
            return Ok(());
        };
        let mut visiting = HashSet::new();
        for (_, field_ty) in &info.fields {
            visit_field(self, name, field_ty.handle(), &mut visiting)?;
        }
        Ok(())
    }

    /// Verify that struct `name` (whose `Self` type is `self_ty`) implements
    /// every method required by trait `tr`, with a matching signature.
    ///
    /// Answers the conformance's witness table: the member satisfying each
    /// method requirement, keyed by the requirement's dispatch symbol. A
    /// trait with no method requirements has no table. A few built-in marker
    /// traits have real lifecycle semantics; other built-ins remain shallow
    /// recognized bounds until their corresponding feature grows.
    pub(super) fn verify_conformance(
        &self,
        name: &str,
        tr: &str,
        self_ty: &Ty,
    ) -> Result<Option<WitnessTable>, TypeError> {
        // Validate the declaration shape even for builtin marker traits.
        // Truth is evaluated at each concrete use, but a malformed
        // `(condition, message)` tuple is always a declaration error. The
        // compiled condition is the premise a conditional builtin
        // conformance (`Copyable where conforms_to(K, Copyable)` over a
        // `var key: Self.K` field) verifies under.
        let declared_condition = self
            .structs
            .get(name)
            .and_then(|info| info.conformance_conditions.get(tr))
            .map(|condition| condition.compiled().cloned())
            .transpose()?;
        // A compiler-known lifecycle trait the program does not declare
        // answers structurally; a registered nominal trait is authoritative.
        if COMPILER_TRAITS.contains(&tr) && !self.traits.contains_key(tr) {
            self.verify_builtin_conformance(name, tr, self_ty, declared_condition.as_ref())?;
            return Ok(None);
        }
        let Some(trait_info) = self.traits.get(tr) else {
            return Ok(None);
        };
        let struct_info = self.structs.get(name).ok_or_else(|| {
            TypeError::InvariantViolation(format!(
                "struct '{name}' was not registered before conformance checking"
            ))
        })?;
        let conformance_assumption = struct_info
            .conformance_conditions
            .get(tr)
            .map(|condition| condition.compiled().cloned())
            .transpose()?;
        let mut witnesses = Vec::new();
        for (mname, req_sigs) in &trait_info.methods {
            let got_sigs =
                struct_info
                    .methods
                    .get(mname)
                    .ok_or_else(|| TypeError::MissingTraitMethod {
                        struct_name: name.to_string(),
                        trait_name: tr.to_string(),
                        method: mname.clone(),
                    })?;
            for req_sig in req_sigs {
                let want = self.requirement_at(
                    &own_origins_past(&self.seam, req_sig, struct_info.params.len(self.ctx))?,
                    self_ty,
                )?;
                let satisfies = |got: &MethodSig| {
                    self.method_satisfies_requirement_under(
                        got,
                        &want,
                        conformance_assumption.as_ref(),
                        mname == "__next__",
                    )
                };
                // A candidate of the requirement's signature whose
                // constraints the conformance cannot prove blocks
                // selecting any other: the lookup is ambiguous until it is
                // disproved, as at the pin.
                let mut undecided = false;
                let mut witness = None;
                for got in got_sigs {
                    if satisfies(got)? {
                        witness = witness.or(Some(got));
                    } else if !got.availability.is_empty() {
                        undecided |= satisfies(&MethodSig {
                            availability: Vec::new(),
                            ..got.clone()
                        })?;
                    }
                }
                let got = witness.filter(|_| !undecided).ok_or_else(|| {
                    TypeError::TraitMethodMismatch {
                        struct_name: name.to_string(),
                        trait_name: tr.to_string(),
                        method: mname.clone(),
                    }
                })?;
                witnesses.push(Witness {
                    requirement: method_lowered_name(
                        self.ctx,
                        TRAIT_DISPATCH,
                        mname,
                        req_sig,
                        None,
                    ),
                    member: qualified_method_symbol(name, mname, got.overload.as_deref()),
                });
            }
        }
        witnesses.sort_by(|left, right| left.requirement.cmp(&right.requirement));
        for (member, req) in &trait_info.comptime_members {
            let witness_constraints = struct_info
                .parameterized_associated
                .get(member)
                .map(|definition| definition.availability.as_slice())
                .filter(|constraints| !constraints.is_empty())
                .or_else(|| {
                    struct_info
                        .associated_constraints
                        .get(member)
                        .map(Vec::as_slice)
                })
                .unwrap_or(&[]);
            // A requirement's clause is stated over its own binders (those
            // of the trait declaring it); the witness's are over the
            // member's, slot by slot.
            let witness = (struct_info.parameterized_associated.get(member)).map(|definition| {
                match &definition.template {
                    MemberTemplate::Value { decls, .. } | MemberTemplate::Type { decls, .. } => {
                        decls.generator(self.ctx)
                    }
                }
            });
            let witness =
                (witness.as_deref()).map(|witness| DeclaredParams::new(self.ctx, witness));
            let requirement_premise = trait_info
                .comptime_constraints
                .get(member)
                .map(|premises| fold_constraint_conjunction(premises))
                .map(|premise| match &witness {
                    Some(witness) => (self.requirement_binder_owners(tr, member).iter())
                        .try_fold(premise, |premise, owner| {
                            rebind_slots(&self.seam, &premise, owner, witness)
                        }),
                    None => Ok(premise),
                })
                .transpose()?;
            for constraint in witness_constraints {
                if matches!(constraint, GenericConstraint::Bool(true)) {
                    continue;
                }
                let covered = conformance_assumption
                    .as_ref()
                    .is_some_and(|premise| self.constraint_implies(premise, constraint))
                    || requirement_premise
                        .as_ref()
                        .is_some_and(|premise| self.constraint_implies(premise, constraint));
                if !covered {
                    let reason = match constraint.condition_and_message() {
                        (_, Some(message)) => format!("constraint failed: {message}"),
                        _ => {
                            format!("associated member constraint is not satisfied: {constraint}")
                        }
                    };
                    return Err(TypeError::BadCall {
                        func: format!("{name}.{member}"),
                        reason,
                    });
                }
            }
            // A parameterized associated type is stored separately and cannot be
            // eagerly evaluated. Its parameterization was validated at declaration;
            // require the definition's explicit parameter count to match the
            // requirement's, and that the requirement is itself parameterized.
            if let Some(parameterized) = struct_info.parameterized_associated.get(member) {
                // A parameterized value witnesses a generator requirement
                // when its signature and result type match it.
                if let (CtMemberReq::Value(expected), MemberTemplate::Value { decls, body }) =
                    (req, &parameterized.template)
                {
                    if !generator_witnesses(&self.seam, decls, body, expected.handle())? {
                        return Err(TypeError::TraitComptimeMemberMismatch {
                            struct_name: name.to_string(),
                            trait_name: tr.to_string(),
                            member: member.clone(),
                        });
                    }
                    continue;
                }
                let (CtMemberReq::Type { bounds, params }, MemberTemplate::Type { .. }) =
                    (req, &parameterized.template)
                else {
                    return Err(TypeError::TraitComptimeMemberMismatch {
                        struct_name: name.to_string(),
                        trait_name: tr.to_string(),
                        member: member.clone(),
                    });
                };
                let required = params.iter().filter(|p| !p.infer_only).count();
                let provided = parameterized
                    .params
                    .iter()
                    .filter(|p| !p.infer_only)
                    .count();
                if required != provided {
                    return Err(TypeError::TraitComptimeMemberMismatch {
                        struct_name: name.to_string(),
                        trait_name: tr.to_string(),
                        member: member.clone(),
                    });
                }
                // Enforce the requirement's bound, not just its arity:
                // instantiate the definition's template with placeholder
                // explicit arguments and check the result. An explicit value
                // parameter has no fabricable placeholder witness; that shape
                // keeps the arity-only contract.
                let placeholders = parameterized
                    .params
                    .iter()
                    .enumerate()
                    .filter(|(_, param)| !param.infer_only)
                    .map(
                        |(index, param)| match constraints::assoc_param_kind(param) {
                            _ if self
                                .origin_binder_at(&parameterized.params, index)
                                .is_some() =>
                            {
                                Some(self.origin_attribute(untracked(self.ctx, false)))
                            }
                            constraints::AssocParamKind::Type => {
                                Some(self.placeholder_argument(param))
                            }
                            constraints::AssocParamKind::Value => None,
                        },
                    )
                    .collect::<Option<Result<Vec<_>, _>>>()
                    .map(|explicit| {
                        self.member_application_arguments(
                            member,
                            &parameterized.params,
                            explicit?,
                            &[],
                        )
                    })
                    .transpose()?;
                if let Some(placeholders) = placeholders {
                    let subject = self.type_handle(self_ty)?;
                    let instantiated =
                        self.associated_type_from_base(subject, member, &placeholders)?;
                    let satisfied = bounds.iter().all(|bound| {
                        self.conforms_to_under_assumption(
                            instantiated,
                            bound,
                            conformance_assumption.as_ref(),
                        )
                    });
                    if !satisfied {
                        return Err(TypeError::TraitComptimeMemberMismatch {
                            struct_name: name.to_string(),
                            trait_name: tr.to_string(),
                            member: member.clone(),
                        });
                    }
                }
                continue;
            }
            let got = struct_info.associated.get(member).ok_or_else(|| {
                TypeError::MissingTraitComptimeMember {
                    struct_name: name.to_string(),
                    trait_name: tr.to_string(),
                    member: member.clone(),
                }
            })?;
            if !self.ct_member_satisfies(got, req, self_ty, conformance_assumption.as_ref()) {
                return Err(TypeError::TraitComptimeMemberMismatch {
                    struct_name: name.to_string(),
                    trait_name: tr.to_string(),
                    member: member.clone(),
                });
            }
        }
        Ok((!witnesses.is_empty()).then(|| WitnessTable {
            trait_name: tr.to_string(),
            witnesses,
        }))
    }

    pub(super) fn method_satisfies_requirement_under(
        &self,
        got: &MethodSig,
        required: &MethodSig,
        conformance_assumption: Option<&GenericConstraint>,
        allow_copyable_iterator_reference: bool,
    ) -> Result<bool, TypeError> {
        // A witness may spell its own binders as it likes, so a clause names
        // them by position on both sides.
        let required_availability = canonical_availability(&self.seam, required)?;
        let availability_is_covered = canonical_availability(&self.seam, got)?
            .iter()
            .zip(&got.availability)
            .all(|(canonical, constraint)| {
                required_availability
                    .iter()
                    .any(|premise| self.constraint_implies(premise, canonical))
                    || conformance_assumption
                        .is_some_and(|premise| self.constraint_implies(premise, constraint))
            });
        if !availability_is_covered {
            return Ok(false);
        }
        // Availability was proved above. Normalize it to the requirement before
        // comparing the remainder of the callable contract. A parameter
        // leaving an origin to inference (`rhs: StringSpan`) takes the
        // requirement's, as it accepts that one among any other.
        let mut normalized = got.clone();
        normalized.availability.clone_from(&required.availability);
        if normalized.arguments.len() == required.arguments.len() {
            let requirements = required.param_handles(self.ctx);
            for (index, witness) in got.param_handles(self.ctx).into_iter().enumerate() {
                let bound = self.bind_unbound_tails(witness, requirements[index]);
                normalized.set_argument_value(&self.seam, index, bound)?;
            }
        }
        if !ref_return_within_subtree(&self.seam, &normalized, required)?
            && !same_ref_return(&self.seam, &normalized, required)?
        {
            // The concrete reference ABI is observed as the abstract value ABI
            // through an explicit checked result adapter.
            let copyable_reference_refinement = allow_copyable_iterator_reference
                && normalized.returns_reference
                && !required.returns_reference
                && normalized.result_ty() == required.result_ty()
                && self.is_copyable_under_assumption(
                    required.result_handle(self.ctx),
                    conformance_assumption,
                );
            if !copyable_reference_refinement {
                return Ok(false);
            }
        }
        method_satisfies_requirement(&self.seam, &normalized, required)
    }

    /// A trait requirement as struct `Self` type `self_ty` must satisfy it:
    /// the requirement's `Self` becomes the struct's type, and receiver
    /// conventions are part of the contract.
    pub(super) fn requirement_at(
        &self,
        req_sig: &MethodSig,
        self_ty: &Ty,
    ) -> Result<MethodSig, TypeError> {
        let subject = self.type_handle(self_ty)?;
        let at = |ty| self.requirement_ty_at(ty, subject);
        // The requirement's result reads its own receiver's mutability, as a
        // conformer's signature does.
        let ret = self.with_signature_arguments(requirement_receiver(req_sig), || {
            at(req_sig.result_handle(self.ctx))
        });
        let mut signature = MethodSig {
            has_self: true,
            refined_self: None,
            custom_self: None,
            synthesized_default: false,
            overload: None,
            generated: false,
            ..req_sig.clone().with_types(&self.seam, at)?
        };
        signature.set_result_value(&self.seam, ret)?;
        Ok(signature)
    }

    /// One type of a requirement's signature at the conformer `self_ty`:
    /// `Self` and its value members replaced, associated types resolved.
    fn requirement_ty_at(&self, ty: AstType, self_ty: AstType) -> AstType {
        self.resolve_assoc_ty(self.substitute_self_members(ty, self_ty))
    }

    /// Prove Copyable without treating a conditional marker declaration as
    /// unconditional. This is used at a conformance boundary where the
    /// conformer's `where` premise is available even though its type remains
    /// symbolic.
    fn is_copyable_under_assumption(
        &self,
        ty: AstType,
        assumption: Option<&GenericConstraint>,
    ) -> bool {
        let ctx = self.ctx;
        let copies = |ty: TypeHandle| self.is_copyable_under_assumption(AstType(ty), assumption);
        if let Some(element) = ty.dyn_cast::<ComptimeListType>(ctx).map(|list| list.0) {
            return copies(element);
        }
        if let Some(elements) = positional_elements(ctx, ty.0) {
            return elements.into_iter().all(copies);
        }
        if let Some(element) = ty.dyn_cast::<VariadicPackType>(ctx).map(|pack| pack.0) {
            return copies(element);
        }
        if let Some(bounds) = ty.type_binder_bounds(ctx) {
            return bounds
                .iter()
                .any(|bound| self.trait_implies(bound, "Copyable"))
                || self.binder_assumed(ty, "Copyable", assumption);
        }
        if let Some(archetype) = ty.dyn_cast::<ParamType>(ctx) {
            // Any but an associated type still depends on substitution or
            // trait context, which is no proof strong enough to change an
            // abstract method ABI.
            return matches!(archetype.0, ParamTypeBody::Assoc { .. })
                && self.archetype_conformance(ty, "Copyable").is_proven();
        }
        let Some(applied) = ty.non_pointer_struct(ctx) else {
            return !ty.isa::<InferType>(ctx) && self.is_copyable(ty);
        };
        let Some(info) = self.structs.get(&applied.symbol) else {
            // A compatibility spelling may produce an opaque nominal
            // type without registering its declaration. That is not a
            // Copyable proof strong enough to change a method ABI.
            return false;
        };
        let Ok(arguments) = self.seam.arguments(&applied.args) else {
            return false;
        };
        let params = info.params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let own = params.argument_view();
        let arguments =
            positional_pack_arguments(self.ctx, &own, &params.view(&arguments)).into_owned();
        let environment = ConstraintEnvironment::declared(&own, &arguments);
        if let Some(methods) = info.methods.get("__copyinit__") {
            // A declared copy initializer suppresses the fieldwise copy
            // path. Its method availability is therefore the real
            // capability; do not fall through to a nominal marker and
            // mistake an unavailable initializer for a usable copy.
            return methods.iter().any(|method| {
                method.availability.iter().all(|condition| {
                    self.eval_constraint_under_assumption(
                        condition,
                        &environment,
                        assumption,
                        &mut HashSet::new(),
                    )
                })
            });
        }
        info.conforms.iter().any(|declared| {
            if !self.trait_implies(declared, "Copyable") {
                return false;
            }
            let Some(condition) = info.conformance_conditions.get(declared) else {
                return true;
            };
            let Ok(condition) = condition.compiled() else {
                return false;
            };
            self.eval_constraint_under_assumption(
                condition,
                &environment,
                assumption,
                &mut HashSet::new(),
            )
        })
    }

    /// Whether `ty` is a type parameter, or a pack's spread, that `assumption`
    /// states conforms to `required`.
    fn binder_assumed(
        &self,
        ty: AstType,
        required: &str,
        assumption: Option<&GenericConstraint>,
    ) -> bool {
        assumption.is_some_and(|known| {
            self.type_binder(ty).is_some_and(|binder| {
                binder_conformance_assumed(&binder, required, known, &|available, required| {
                    self.trait_implies(available, required)
                })
            })
        })
    }

    /// The type parameter `ty` is, as a `where` clause names it.
    pub(super) fn type_binder(&self, ty: AstType) -> Option<ParamRef> {
        ty.type_binder(self.ctx)?.reference().ok()
    }

    pub(super) fn verify_builtin_conformance(
        &self,
        name: &str,
        tr: &str,
        self_ty: &Ty,
        assumption: Option<&GenericConstraint>,
    ) -> Result<(), TypeError> {
        let ok = match tr {
            "Copyable" => self.struct_copyable_conformance_ok(name, assumption),
            "ImplicitlyCopyable" => {
                self.struct_implicitly_copyable_conformance_ok(name, assumption)
            }
            // A declared narrowing conformance (`Movable where False`)
            // verifies at declaration like `Deinitable where False`;
            // effectiveness is enforced at the transfer/consuming use sites.
            // Layout/backend markers remain accepted-but-shallow.
            _ => true,
        };
        if ok {
            Ok(())
        } else {
            Err(TypeError::TraitNotSatisfied {
                param: "Self".to_string(),
                ty: self_ty.to_string(),
                trait_name: tr.to_string(),
                reason: self.trait_failure_reason(self.asked(self_ty), tr),
            })
        }
    }

    pub(super) fn ct_member_satisfies(
        &self,
        value: &ParamExpr,
        req: &CtMemberReq,
        self_ty: &Ty,
        conformance_assumption: Option<&GenericConstraint>,
    ) -> bool {
        match req {
            // A literal witnesses the type it materializes as (`comptime
            // NAME = "a"` for `comptime NAME: String`).
            CtMemberReq::Value(expected) => {
                let actual = self.param_expr_ty(value, self.asked(self_ty));
                actual.is_some_and(|actual| {
                    actual.generator_converts(self.ctx, expected.handle())
                        || (self.seam.ty(actual)).is_ok_and(|actual| {
                            self.converts_by_origins(self.asked(&actual), expected.handle())
                        })
                }) || value
                    .as_constant()
                    .cloned()
                    .and_then(|constant| constant.materialize_as(expected.ty()))
                    .is_some()
            }
            CtMemberReq::Type { bounds, .. } => {
                let Some(ty) = value.as_type() else {
                    return false;
                };
                let ty = self.asked(ty);
                bounds.iter().all(|bound| {
                    self.conforms_to_under_assumption(ty, bound, conformance_assumption)
                })
            }
        }
    }

    pub(super) fn conforms_to_under_assumption(
        &self,
        ty: AstType,
        required: &str,
        assumption: Option<&GenericConstraint>,
    ) -> bool {
        self.conforms_to_under_assumption_inner(ty, required, assumption, &mut HashSet::new())
    }

    pub(super) fn conforms_to_under_assumption_inner(
        &self,
        ty: AstType,
        required: &str,
        assumption: Option<&GenericConstraint>,
        visiting: &mut HashSet<(String, String)>,
    ) -> bool {
        if self.conforms_to(ty, required) {
            return true;
        }
        if let Some(binder) = self.type_binder(ty) {
            let needed = GenericConstraint::Conforms {
                operand: ConstraintOperand::Param(binder),
                trait_name: required.to_string(),
            };
            return assumption.is_some_and(|known| self.constraint_implies(known, &needed));
        }
        let Some(applied) = ty.non_pointer_struct(self.ctx) else {
            return false;
        };
        let key = (applied.symbol.clone(), required.to_string());
        if !visiting.insert(key.clone()) {
            return false;
        }
        let result = self.structs.get(&applied.symbol).is_some_and(|info| {
            info.conforms.iter().any(|declared| {
                if declared != required && !self.trait_refines(declared, required) {
                    return false;
                }
                let Some(condition) = info.conformance_conditions.get(declared) else {
                    return true;
                };
                let Ok(condition) = condition.compiled() else {
                    return false;
                };
                let Ok(args) = self.seam.arguments(&applied.args) else {
                    return false;
                };
                let params = info.params.generator(self.ctx);
                let params = DeclaredParams::new(self.ctx, &params);
                let own = params.argument_view();
                let args =
                    positional_pack_arguments(self.ctx, &own, &params.view(&args)).into_owned();
                let environment = ConstraintEnvironment::declared(&own, &args);
                self.eval_constraint_under_assumption(condition, &environment, assumption, visiting)
            })
        });
        visiting.remove(&key);
        result
    }

    pub(super) fn eval_constraint_under_assumption(
        &self,
        constraint: &GenericConstraint,
        environment: &ConstraintEnvironment<'_>,
        assumption: Option<&GenericConstraint>,
        visiting: &mut HashSet<(String, String)>,
    ) -> bool {
        use GenericConstraint::{And, Conforms, Located, Not, Or, WithMessage};
        match constraint {
            WithMessage(condition, _) | Located(condition, _) => {
                self.eval_constraint_under_assumption(condition, environment, assumption, visiting)
            }
            Conforms {
                operand: operand @ ConstraintOperand::Values(_),
                trait_name,
            } => self.constraint_value(operand, environment).is_some_and(
                |argument| match &argument {
                    TyArg::Val(_) if let Some(types) = argument.type_list_elements() => {
                        types.iter().all(|ty| {
                            self.conforms_to_under_assumption_inner(
                                self.asked(ty),
                                trait_name,
                                assumption,
                                visiting,
                            )
                        })
                    }
                    // A pack bound to another declaration's pack that is
                    // still a parameter (`Tuple[*Self.Ts]`): its elements
                    // are that pack's, whose bound or the premise decides.
                    TyArg::Ty(pack) => {
                        let pack = self.asked(pack);
                        pack.is_pack_spread(self.ctx)
                            && (self.conforms_to(pack, trait_name)
                                || self.binder_assumed(pack, trait_name, assumption))
                    }
                    TyArg::Val(_) | TyArg::Origin(..) => false,
                },
            ),
            Conforms {
                operand,
                trait_name,
            } => {
                self.constraint_value(operand, environment)
                    .is_some_and(|argument| match argument {
                        TyArg::Ty(ty) => self.conforms_to_under_assumption_inner(
                            self.asked(&ty),
                            trait_name,
                            assumption,
                            visiting,
                        ),
                        TyArg::Val(_) | TyArg::Origin(..) => false,
                    })
            }
            And(left, right) => {
                self.eval_constraint_under_assumption(left, environment, assumption, visiting)
                    && self.eval_constraint_under_assumption(
                        right,
                        environment,
                        assumption,
                        visiting,
                    )
            }
            Or(left, right) => {
                self.eval_constraint_under_assumption(left, environment, assumption, visiting)
                    || self.eval_constraint_under_assumption(
                        right,
                        environment,
                        assumption,
                        visiting,
                    )
            }
            // Do not derive a negative proposition from an unknown symbolic
            // fact. Exact non-conformance constraints continue through the
            // ordinary evaluator when their arguments are concrete.
            Not(_) => self.eval_generic_constraint(constraint, environment),
            _ => self.eval_generic_constraint(constraint, environment),
        }
    }

    /// The value type of a folded compile-time expression: a constant's
    /// ([`Self::ct_value_ty`]), or a symbolic value's own, a type pack's
    /// raw list included.
    pub(super) fn param_expr_ty(&self, value: &ParamExpr, self_ty: AstType) -> Option<AstType> {
        match value.as_constant() {
            Some(constant) => self.ct_value_ty(constant, self_ty),
            None => value
                .meta()
                .value_ty()
                .map(|ty| self.asked(&ty))
                .or_else(|| self.type_pack_list_ty(value)),
        }
    }

    /// The type of the constant `value`, of a position of the type `self_ty`
    /// where the constant alone does not say it.
    pub(super) fn ct_value_ty(&self, value: &CtValue, self_ty: AstType) -> Option<AstType> {
        let ctx = self.ctx;
        let of = |ty: Ty| Some(self.asked(&ty));
        let node = |ty: TypeHandle| Some(AstType(ty));
        match value {
            CtValue::Int(_) => of(Ty::int()),
            // A closed raw parameter list holds its elements as a tuple.
            CtValue::Tuple(values)
                if let Some(element) =
                    self_ty.dyn_cast::<ParamListType>(ctx).map(|list| list.0) =>
            {
                let element = AstType(element);
                let types = values
                    .iter()
                    .map(|value| self.ct_value_ty(value, element))
                    .collect::<Option<Vec<_>>>()?;
                let first = types.first().copied().unwrap_or(element);
                types
                    .iter()
                    .all(|ty| ty.is_equal_canon(ctx, first))
                    .then(|| AstType(ParamListType::get(ctx, first.0).into()))
            }
            CtValue::UInt(_) => of(Ty::uint()),
            CtValue::Index(_) => of(Ty::index()),
            CtValue::Float(_) => of(Ty::float64()),
            CtValue::IntLiteral(value) => of(Ty::int_literal_of(value)),
            CtValue::FloatLiteral(value) => of(Ty::float_literal_of(value)),
            CtValue::Bool(_) => of(Ty::bool()),
            CtValue::None => of(Ty::none()),
            CtValue::Str(text) => of(Ty::string_literal_of(text)),
            CtValue::Dtype(_) => of(Ty::kgen_dtype()),
            CtValue::Trait(traits) => Some(AstType::trait_metatype(ctx, traits.clone())),
            CtValue::KgenString(_) => node(StringType::get(ctx).into()),
            CtValue::PopIntLiteral(_) => node(IntLiteralType::get(ctx).into()),
            CtValue::PopFloatLiteral(_) => node(FloatLiteralType::get(ctx).into()),
            CtValue::MlirAttr(_) => node(DeferredType::get(ctx).into()),
            CtValue::KgenTarget(_) => node(TargetType::get(ctx).into()),
            CtValue::PopArray { .. } => value.pop_array_type().and_then(of),
            CtValue::Generator(generator) => of(generator.ty()),
            // A function symbol holds no signature: a bare one has the type
            // of the module function or static it names, so a slot's open
            // binders solve from it (`[inc]` or `[S.triple]` at `f: def(var
            // Int) thin -> R` binds `R`), and any other the callable type of
            // the slot it binds.
            CtValue::FuncSymbol(function) => function
                .is_bare()
                .then(|| self.function_symbol_signature(&function.symbol))
                .flatten()
                .filter(|ty| ty.isa::<FuncType>(ctx))
                .or_else(|| self_ty.callable(ctx).map(|_| self_ty)),
            CtValue::Simd { dtype, lanes } => of(mojito_types::types::canonical_simd_ty(
                *dtype,
                lanes.len() as i64,
            )),
            CtValue::Struct { name, .. } => node(application(ctx, name, Vec::new())),
            CtValue::Variant { alternatives, .. } => {
                let alternatives = alternatives.iter().map(|ty| self.asked(ty).0).collect();
                node(VariantType::get(ctx, alternatives).into())
            }
            CtValue::Tuple(values) => values
                .iter()
                .map(|value| self.ct_value_ty(value, self_ty).map(|ty| ty.0))
                .collect::<Option<Vec<_>>>()
                .map(|elements| {
                    let storage = self_ty.isa::<LiteralStructType>(ctx)
                        || self_ty.isa::<RuntimePackType>(ctx);
                    AstType(if storage {
                        LiteralStructType::get(ctx, elements).into()
                    } else {
                        let elements = elements.into_iter().map(PayloadTyArg::Ty).collect();
                        application(ctx, LangItem::Tuple.linked(), elements)
                    })
                }),
            CtValue::List(values) => {
                let types = values
                    .iter()
                    .map(|value| self.ct_value_ty(value, self_ty))
                    .collect::<Option<Vec<_>>>()?;
                let (first, rest) = types.split_first()?;
                let element = self.seam.ty(*first).ok()?;
                rest.iter()
                    .all(|ty| {
                        (self.seam.ty(*ty)).is_ok_and(|ty| {
                            self.converts_by_origins(self.asked(&ty), self.asked(&element))
                        })
                    })
                    .then(|| {
                        let element = PayloadTyArg::Ty(first.0);
                        AstType(application(ctx, LangItem::List.linked(), vec![element]))
                    })
            }
            // A residual is typed by [`Self::param_expr_ty`].
            CtValue::Pointer { .. }
            | CtValue::StoreToMem(_)
            | CtValue::Type(_)
            | CtValue::RemovedArg => None,
        }
    }

    /// Whether `ty` is proven to conform to trait `tr`, as upstream's
    /// `provenConformsTo` asks [`Self::conformance`].
    pub(super) fn conforms_to(&self, ty: AstType, tr: &str) -> bool {
        self.conformance(ty, tr).is_proven()
    }

    /// How `ty` conforms to trait `tr`, upstream's `doesConformTo`. A struct
    /// answers by its declaration, a conditional one by its condition under
    /// the scope's assumptions. An archetype (a type parameter or an
    /// associated projection) conforms to what its bounds provide and is
    /// unknown otherwise. A leaf type answers a built-in trait by its shape
    /// and a library trait as the upstream struct it stands in for
    /// declares.
    pub(super) fn conformance(&self, ty: AstType, tr: &str) -> Conformance {
        let ctx = self.ctx;
        if let Some(element) = self.opaque_element(ty) {
            return self.conformance(element, tr);
        }
        // Every type is a `!kgen.type`, while a binder of it implies no
        // trait, not even `AnyType`.
        if tr == TYPE_OF_ALL_TYPES || self.has_assumed_conformance(ty, tr) {
            return Conformance::Proven;
        }
        if let Some(applied) = ty.non_pointer_struct(ctx) {
            return self.struct_trait_conformance(ty, &applied, tr);
        }
        // A `SIMD` or a `Pointer` answers a trait its declaration lists
        // as the struct it is; the traits its module does not declare yet
        // keep the model.
        let declared = self.traits.contains_key(tr);
        if let Some(applied) = ty.dyn_cast::<StructType>(ctx)
            && struct_trait_rule(tr, declared) == StructTraitRule::Declared
            && self.structs.get(&applied.symbol).is_some_and(|info| {
                info.conforms
                    .iter()
                    .any(|declared| self.trait_implies(declared, tr))
            })
        {
            return self.struct_conformance(&applied.symbol, &applied.args, tr);
        }
        if let Some(archetype) = ty.dyn_cast::<ParamType>(ctx) {
            return match archetype.0 {
                ParamTypeBody::Binder { .. } | ParamTypeBody::Assoc { .. } => {
                    self.archetype_conformance(ty, tr)
                }
                ParamTypeBody::Expr(_) => self.expression_conformance(ty, tr),
                ParamTypeBody::SelfType => Conformance::Unknown,
            };
        }
        if ty.isa::<InferType>(ctx) {
            return Conformance::Unknown;
        }
        let element = &mut |element: AstType, tr: &str| self.conformance(element, tr);
        if COMPILER_TRAITS.contains(&tr) && !declared {
            return (ty.leaf_conformance(ctx, tr, element)).unwrap_or(Conformance::Unknown);
        }
        ty.modeled_conformance(ctx, tr, element)
    }

    /// How the type expression `ty`, still open, conforms to `tr`.
    fn expression_conformance(&self, ty: AstType, tr: &str) -> Conformance {
        let ctx = self.ctx;
        // A spread of a tabulated list (`variadic_ptr_map` of a pack)
        // conforms as its every element does.
        if let Some(list) = ty.list_spread(ctx)
            && let PayloadNode::ListTabulate { element, .. } = &list.get(ctx).node
        {
            return self.conformance(AstType(resolve(ctx, *element)), tr);
        }
        // A conditional type (`Int if n > 0 else Float64`) whose
        // condition is still open conforms as both its arms agree.
        ty.conditional_parts(ctx)
            .map(|(_, then_ty, else_ty)| {
                (self.conformance(then_ty, tr), self.conformance(else_ty, tr))
            })
            .filter(|(left, right)| left == right)
            .map_or(Conformance::Unknown, |(agreed, _)| agreed)
    }

    /// Whether the scope's assumptions state that the type parameter `ty`
    /// conforms to `required`, or to a trait implying it: an enclosing
    /// `where` clause or `comptime` condition's positive atom over its
    /// binder (see [`Self::guaranteed_facts`]).
    pub(super) fn has_assumed_conformance(&self, ty: AstType, required: &str) -> bool {
        self.assumed_bounds(ty).iter().any(|available| {
            available == required
                || self.trait_refines(available, required)
                || builtin_trait_implies(available, required)
        })
    }

    /// The traits the scope's assumptions state the type parameter `ty`
    /// conforms to, innermost scope first.
    pub(super) fn assumed_bounds(&self, ty: AstType) -> Vec<String> {
        let Some(binder) = ty.type_binder(self.ctx) else {
            return Vec::new();
        };
        let mut assumed: Vec<String> = Vec::new();
        for (_, available) in self
            .assumptions
            .borrow()
            .iter()
            .rev()
            .flatten()
            .filter_map(|known| self.binder_fact(known))
            .filter(|(subject, _)| is_declared_by(&binder, subject))
        {
            if !assumed.contains(&available) {
                assumed.push(available);
            }
        }
        assumed
    }

    /// The binder a conformance fact states something of, and the trait it
    /// states: a `conforms_to` or `IsTrivially*` atom (under the predicate's
    /// spelling) over a type parameter, or a pack's `conforms_to`.
    pub(super) fn binder_fact(&self, known: &ParamExpr) -> Option<(ParamId, String)> {
        let binder = |subject: &ParamExpr| {
            let ParamKind::TypeShape(ty) = subject.kind() else {
                return None;
            };
            Some(self.type_binder(self.seam.handle(ty).ok()?)?.id)
        };
        match known.kind() {
            ParamKind::Conforms {
                subject,
                trait_name,
            } => Some((binder(subject)?, trait_name.clone())),
            ParamKind::Trivial { lifecycle, subject } => Some((
                binder(subject)?,
                mojito_types::types::trivial_predicate_spelling(*lifecycle).to_string(),
            )),
            ParamKind::PackQuery {
                pack,
                query: mojito_types::param_expr::PackQuery::Conforms(trait_name),
            } => Some((pack.as_decl_ref()?.id.clone(), trait_name.clone())),
            _ => None,
        }
    }

    /// The conformance facts the elaborator decides a `where` clause or a
    /// `comptime if` from, as upstream decides a conformance when a clause
    /// asks it: the program's own traits with their parents, and each own
    /// struct's declared conformances and synthesized lifecycle rows. No
    /// struct is answered here for any other trait; a package struct's
    /// declaration carries the same facts.
    pub(super) fn conformance_facts(
        &self,
    ) -> Result<mojito_checked::checked::ConformanceFacts, TypeError> {
        let mut traits = self
            .traits
            .own()
            .iter()
            .map(|(name, info)| {
                Ok(mojito_dialect::declaration::TraitDeclaration {
                    name: name.clone(),
                    param_decls: vec![mojito_dialect::declaration::TraitDeclaration::self_binder(
                        name,
                    )],
                    refines: info.refines.clone(),
                    requirements: info
                        .requirements
                        .iter()
                        .map(|(name, arity, overload)| {
                            let sig = &info.methods[name][*overload];
                            Ok(mojito_dialect::declaration::TraitRequirement {
                                name: name.clone(),
                                arity: *arity,
                                dispatch: method_lowered_name(
                                    self.ctx,
                                    "__trait_dispatch",
                                    name,
                                    sig,
                                    None,
                                ),
                                param_names: sig.names.clone(),
                                param_types: sig
                                    .arguments
                                    .iter()
                                    .map(|ty| ty.ty().clone())
                                    .collect(),
                                // Lowering gives a requirement without a
                                // body its parameters' default attributes.
                                defaults: vec![None; sig.names.len()],
                                param_conventions: sig.conventions.clone(),
                                variadic_index: sig.variadic_index,
                                required: sig.required.clone(),
                                positional_only: sig.positional_only,
                                keyword_only: sig.keyword_only,
                                variadic: sig.variadic.clone().map(TableType::into_ty),
                                kw_variadic: sig.kw_variadic.clone().map(TableType::into_ty),
                                variadic_convention: sig.variadic_convention,
                                receiver_convention: sig.self_convention,
                                receiver_ref: (sig.receiver_ref.as_ref())
                                    .map(|reference| held(self.seam.reference_record(reference)))
                                    .transpose()?,
                                implicit_origins: sig.implicit_origins,
                                param_decls: held(self.seam.declared(sig.declared.handle()))?,
                                return_type: sig.result_ty().clone(),
                            })
                        })
                        .collect::<Result<_, TypeError>>()?,
                })
            })
            .collect::<Result<Vec<_>, TypeError>>()?;
        traits.sort_by(|left, right| left.name.cmp(&right.name));
        let own = self.structs.own();
        let structs = own
            .iter()
            .map(|(name, info)| {
                let rows = LIFECYCLE_TRAITS
                    .iter()
                    .filter_map(|required| {
                        let conditions =
                            self.struct_conformance_conditions(name, info, required)?;
                        Some(mojito_dialect::declaration::StructConformance {
                            trait_name: (*required).to_string(),
                            conditions,
                        })
                    })
                    .collect::<Vec<_>>();
                (name.clone(), rows)
            })
            .collect();
        let declared = own
            .iter()
            .map(|(name, info)| (name.clone(), declared_conformances(info)))
            .collect();
        let associated = own
            .iter()
            .map(|(name, info)| {
                let mut members: Vec<(String, AstType)> = info
                    .associated
                    .iter()
                    .filter_map(|(member, value)| {
                        Some((member.clone(), self.asked(value.as_type()?)))
                    })
                    .collect();
                members.sort_by(|left, right| left.0.cmp(&right.0));
                (name.clone(), members)
            })
            .filter(|(_, members)| !members.is_empty())
            .collect();
        let associated_values = own
            .iter()
            .map(|(name, info)| {
                let mut members: Vec<(String, ParamExpr)> = info
                    .associated
                    .iter()
                    .filter(|(_, value)| {
                        value.as_type().is_none()
                            && value.as_constant().is_none_or(|constant| {
                                !mojito_types::types::ct_value_is_symbolic(constant)
                            })
                    })
                    .map(|(member, value)| (member.clone(), value.clone()))
                    .collect();
                members.sort_by(|left, right| left.0.cmp(&right.0));
                (name.clone(), members)
            })
            .filter(|(_, members)| !members.is_empty())
            .collect();
        let parameterized_associated = own
            .iter()
            .map(|(name, info)| {
                let mut members = info
                    .parameterized_associated
                    .iter()
                    .filter_map(|(member, declared)| {
                        declared.checked_fact(self.ctx, member, |params, index| {
                            self.origin_binder_at(params, index).is_some()
                        })
                    })
                    .collect::<Vec<_>>();
                members.sort_by(|left, right| left.name.cmp(&right.name));
                (name.clone(), members)
            })
            .filter(|(_, members)| !members.is_empty())
            .collect();
        let parameterized_values = own
            .iter()
            .map(|(name, info)| {
                let mut members = info
                    .parameterized_associated
                    .iter()
                    .map(|(member, declared)| declared.checked_value_fact(&self.seam, member))
                    .collect::<Result<Vec<_>, _>>()?;
                members.sort_by(|left, right| left.name.cmp(&right.name));
                Ok((name.clone(), members))
            })
            .filter(|members| !matches!(members, Ok((_, members)) if members.is_empty()))
            .collect::<Result<_, TypeError>>()?;
        let fieldwise_conventions = own
            .iter()
            .filter(|(_, info)| info.fieldwise_init)
            .map(|(name, info)| (name.clone(), self.fieldwise_conventions(info)))
            .collect();
        let witness_tables = own
            .iter()
            .filter(|(_, info)| !info.witness_tables.is_empty())
            .map(|(name, info)| (name.clone(), info.witness_tables.clone()))
            .collect();
        Ok(mojito_checked::checked::ConformanceFacts {
            traits,
            structs,
            declared,
            associated,
            parameterized_associated,
            associated_values,
            parameterized_values,
            fieldwise_conventions,
            witness_tables,
        })
    }

    /// The parameter conventions of the fieldwise `__init__` synthesized
    /// for `info`, as upstream's `StructEmitter::synthesizeFieldwiseInit`
    /// declares them from each field type's register passability: a read
    /// for a register-passable-trivial field (`ImmReg`), whose copy is the
    /// value itself, and `var` (`OwnedMem`) for any other, so a copy
    /// happens in the caller, where a transfer or temporary elides it.
    pub(super) fn fieldwise_conventions(
        &self,
        info: &StructInfo,
    ) -> Vec<Option<mojito_ast::ast::ArgConvention>> {
        info.fields
            .iter()
            .map(|(_, ty)| {
                (!self.is_trivial_register_passable(ty.handle()))
                    .then_some(mojito_ast::ast::ArgConvention::Var)
            })
            .collect()
    }

    /// Reject a trait the conformance list names more than once with
    /// constraints whose canonical conditions differ, as upstream does: an
    /// entry without `where` is the condition `True`, and a closed
    /// condition folds to its verdict.
    fn check_repeated_conformances(
        &self,
        declaration: &StructDeclaration<'_>,
    ) -> Result<(), TypeError> {
        let mut seen: Vec<&str> = Vec::new();
        let repeated = trait_entry_names(declaration.conforms).filter(|trait_name| {
            let repeat = seen.contains(trait_name);
            seen.push(trait_name);
            repeat
        });
        let Some(info) = self.structs.get(declaration.name) else {
            return Ok(());
        };
        let params = self.argument_params(&info.params);
        for trait_name in repeated {
            let written = trait_entry_names(declaration.conforms)
                .filter(|listed| *listed == trait_name)
                .count();
            let conditions = declaration
                .conformance_conditions
                .iter()
                .filter(|(conditioned, _)| conditioned.identifier() == Some(trait_name))
                .map(|(_, condition)| {
                    self.in_param_scope(&params, |this| this.compile_condition(&params, condition))
                        .map(|compiled| self.fold_closed_constraint(compiled).canonical())
                })
                .collect::<Result<Vec<_>, _>>()?;
            let unconditioned =
                (conditions.len() < written).then_some(GenericConstraint::Bool(true));
            let mut all = conditions.iter().chain(unconditioned.as_ref());
            let first = all.next();
            if all.any(|condition| Some(condition) != first) {
                return Err(TypeError::RepeatedConformance(
                    declared_trait_name(trait_name).to_string(),
                ));
            }
        }
        Ok(())
    }

    /// The conditions under which an instance of the struct `name` conforms
    /// to `required`, each over the struct's own binders: any one holding
    /// proves it, and none means no instance conforms. `required` may be an
    /// `IsTrivially*` spelling, whose row is the predicate's. `None` where
    /// the answer is not a function of the declared conformances (a type that
    /// answers by its elements before its specialization exists).
    fn struct_conformance_conditions(
        &self,
        name: &str,
        info: &StructInfo,
        required: &str,
    ) -> Option<Vec<GenericConstraint>> {
        let always = || vec![GenericConstraint::Bool(true)];
        let trivial = mojito_types::types::trivial_predicate_name(required);
        if !info.params.takes_arguments(self.ctx) {
            let self_ty = AstType(application(self.ctx, name, Vec::new()));
            let holds = trivial.map_or_else(
                || self.conforms_to(self_ty, required),
                |kind| self.is_trivially(kind, self_ty),
            );
            return Some(if holds { always() } else { Vec::new() });
        }
        // The conditions of the declared conformances `accepts` admits. One
        // whose condition does not compile proves nothing.
        let declared = |accepts: &dyn Fn(&str) -> bool| -> Vec<GenericConstraint> {
            info.conforms
                .iter()
                .filter(|declared| accepts(declared))
                .filter_map(|declared| match info.conformance_conditions.get(declared) {
                    Some(condition) => condition.compiled().ok().cloned(),
                    None => Some(GenericConstraint::Bool(true)),
                })
                .collect()
        };
        let refining =
            |declared: &str| declared == required || self.trait_refines(declared, required);
        if let Some(kind) = trivial {
            let register_passable = declared(&|declared: &str| {
                self.is_or_refines(declared, LangItem::TrivialRegisterPassable)
            });
            return self.trivial_lifecycle_conditions(name, info, kind, register_passable);
        }
        let lifecycle = match struct_trait_rule(required, self.traits.contains_key(required)) {
            StructTraitRule::Lifecycle => required,
            StructTraitRule::Declared => return Some(declared(&refining)),
            StructTraitRule::Always => return Some(always()),
        };
        Some(match lifecycle {
            "Copyable" => {
                let family = |declared: &str| self.trait_implies(declared, "Copyable");
                if info.conforms.iter().any(|declared| family(declared)) {
                    declared(&family)
                } else if info.methods.contains_key("__copyinit__") {
                    always()
                } else {
                    Vec::new()
                }
            }
            "ImplicitlyCopyable" if self.struct_implicitly_copyable_conformance_ok(name, None) => {
                declared(&|declared| self.trait_implies(declared, "ImplicitlyCopyable"))
            }
            "ImplicitlyCopyable" => Vec::new(),
            _ => {
                if info.conforms.iter().any(|declared| declared == required) {
                    declared(&refining)
                } else {
                    always()
                }
            }
        })
    }

    /// The row of `IsTrivially*[Self]` for a generic struct, as
    /// [`Self::is_trivially`] answers it: the `register_passable` conditions
    /// of a declared `TrivialRegisterPassable`, or the base capability with
    /// the struct's declared hook for the facet
    /// ([`mojito_types::types::trivial_hook_name`]) holding, or, where it
    /// declares none, with no user lifecycle member for the facet and every
    /// field trivial, as upstream's `IsTriviallyDeinitable` reads the
    /// `__unsafe_is_trivially_deinitable` witness
    /// `populateSpecialFnIsTrivial` synthesizes for a struct that declares
    /// none.
    fn trivial_lifecycle_conditions(
        &self,
        name: &str,
        info: &StructInfo,
        kind: mojito_types::types::TrivialLifecycle,
        mut register_passable: Vec<GenericConstraint>,
    ) -> Option<Vec<GenericConstraint>> {
        use mojito_types::types::TrivialLifecycle;
        // An unconditional `TrivialRegisterPassable` proves every facet at
        // every instance, whatever its fields' binders leave open.
        if register_passable.contains(&GenericConstraint::Bool(true)) {
            return Some(vec![GenericConstraint::Bool(true)]);
        }
        let hook = info
            .associated
            .get(mojito_types::types::trivial_hook_name(kind));
        if hook.is_none() && user_lifecycle_defeats(info, kind) {
            return Some(register_passable);
        }
        let base = match kind {
            TrivialLifecycle::Movable => "Movable",
            TrivialLifecycle::Copyable => "Copyable",
            TrivialLifecycle::Deinitable => "Deinitable",
        };
        let capability = self
            .struct_conformance_conditions(name, info, base)?
            .into_iter()
            .reduce(|left, right| GenericConstraint::Or(Box::new(left), Box::new(right)));
        if let Some(hook) = hook {
            let holds = match hook.as_bool() {
                Some(true) => capability,
                Some(false) => None,
                None => capability.map(|capability| {
                    // A residual hook is an expression operand; a value
                    // operand is closed.
                    let operand = hook.as_constant().cloned().map_or_else(
                        || ConstraintOperand::Expr(hook.clone()),
                        ConstraintOperand::Value,
                    );
                    let holds = GenericConstraint::Eq(
                        operand,
                        ConstraintOperand::Value(CtValue::Bool(true)),
                    );
                    match capability {
                        GenericConstraint::Bool(true) => holds,
                        capability => GenericConstraint::And(Box::new(capability), Box::new(holds)),
                    }
                }),
            };
            register_passable.extend(holds);
            return Some(register_passable);
        }
        // A field whose facet no binder decides is folded here, as it holds
        // or fails at every instance: a concrete type answers either way,
        // and a scalar or pointer over a binder answers where its structure
        // proves the facet; one a binder decides stays a conjunct.
        let mut fieldwise = Some(capability?);
        for (_, field_ty) in &info.fields {
            let held = field_ty.handle();
            let decided = if held.is_symbolic(self.ctx) {
                ((held.is_simd(self.ctx) || held.is_pointer(self.ctx))
                    && self.is_trivially(kind, held))
                .then_some(true)
            } else {
                Some(self.is_trivially(kind, held))
            };
            fieldwise = match decided {
                Some(true) => fieldwise,
                Some(false) => None,
                None => fieldwise.map(|joined| {
                    GenericConstraint::And(
                        Box::new(joined),
                        Box::new(GenericConstraint::Trivial(
                            kind,
                            ConstraintOperand::Type(field_ty.ty().clone()),
                        )),
                    )
                }),
            };
        }
        register_passable.extend(fieldwise);
        Some(register_passable)
    }

    fn struct_conformance_applies(&self, applied: &StructType, required: LangItem) -> bool {
        self.struct_conformance(&applied.symbol, &applied.args, required.linked())
            .is_proven()
    }

    /// How the struct `name` applied to `args` conforms to `required` by its
    /// declared conformances: a declared trait that is `required` or refines
    /// it, under that declaration's condition.
    fn struct_conformance(&self, name: &str, args: &[PayloadTyArg], required: &str) -> Conformance {
        // A minted value specialization not registered here (the
        // specialization oracle predates the clone) answers as its template
        // applied to the baked values.
        let demangled;
        let (name, args) = match self.structs.get(name) {
            Some(_) => (name, args),
            None => match mojito_symbol::symbol::demangle_specialization(name) {
                Some((template, values)) if self.structs.contains_key(template) => {
                    let baked = |value| self.seam.argument(&TyArg::value(value));
                    let Ok(values) = values.into_iter().map(baked).collect::<Result<Vec<_>, _>>()
                    else {
                        return Conformance::Refuted;
                    };
                    demangled = values;
                    (template, demangled.as_slice())
                }
                _ => return Conformance::Refuted,
            },
        };
        let Some(info) = self.structs.get(name) else {
            return Conformance::Refuted;
        };
        info.conforms
            .iter()
            .filter(|declared| *declared == required || self.trait_refines(declared, required))
            .map(|declared| self.declared_conformance(info, args, declared))
            .fold(Conformance::Refuted, Conformance::or)
    }

    /// How a struct's conformance condition holds under `args`: the
    /// condition compiled against the struct's own binders, judged under the
    /// arguments bound to them by identity. A residual the scope's
    /// assumptions do not prove is unknown, as upstream's
    /// `canDischargeConstraintsInScope` leaves it.
    fn conformance_condition(
        &self,
        info: &StructInfo,
        args: &[PayloadTyArg],
        condition: &HeaderCondition,
    ) -> Conformance {
        let (Ok(condition), Ok(args)) = (condition.compiled(), self.seam.arguments(args)) else {
            return Conformance::Refuted;
        };
        // A sole variadic parameter binds every positional argument as one
        // pack.
        let params = info.params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let own = params.argument_view();
        let arguments = positional_pack_arguments(self.ctx, &own, &params.view(&args)).into_owned();
        let environment = ConstraintEnvironment::declared(&own, &arguments);
        match self.constraint_verdict(condition, &environment) {
            Ok(ConstraintVerdict::Proven) => Conformance::Proven,
            Ok(ConstraintVerdict::Residual(proposition))
                if self.assumptions_prove(&proposition) =>
            {
                Conformance::Proven
            }
            Ok(ConstraintVerdict::Residual(_)) => Conformance::Unknown,
            Ok(ConstraintVerdict::Disproven) | Err(_) => Conformance::Refuted,
        }
    }

    pub(super) fn trait_refines(&self, candidate: &str, required: &str) -> bool {
        refines_trait(&self.traits, candidate, required)
    }

    /// Whether the declared trait `candidate` is the lang trait `item` or
    /// refines it.
    pub(super) fn is_or_refines(&self, candidate: &str, item: LangItem) -> bool {
        candidate == item.linked() || self.trait_refines(candidate, item.linked())
    }

    /// The owner of the own binders of trait `trait_name`'s `comptime`
    /// member `member`, and of each refined trait's, over which a
    /// requirement it inherits is stated.
    fn requirement_binder_owners(&self, trait_name: &str, member: &str) -> Vec<String> {
        let mut owners = Vec::new();
        let mut pending = vec![trait_name];
        while let Some(name) = pending.pop() {
            let owner = requirement_binder_owner(name, member);
            if owners.contains(&owner) {
                continue;
            }
            owners.push(owner);
            if let Some(info) = self.traits.get(name) {
                pending.extend(info.refines.iter().map(String::as_str));
            }
        }
        owners
    }

    /// Whether a type parameter bounded by `bound` constructs with no
    /// arguments (`HasherType()`): the bound, or a trait it refines,
    /// declares the nullary `__init__` requirement the construction calls,
    /// as the library's `Defaultable` does.
    pub(super) fn bound_default_constructs(&self, bound: &str) -> bool {
        self.nullary_initializer(bound).is_some()
    }

    /// The initializer witness `T()` calls on `ty` (`Ts[i]()`, `FT()`), as
    /// upstream's sema names `#kgen.get_witness` at selection: the nullary
    /// `__init__` the first of `ty`'s bounds or assumptions declaring one,
    /// itself or through a trait it refines, declares; else `Defaultable`'s,
    /// which a conformance the pin proves of `ty` supplies. `None` when
    /// neither declares one.
    pub(super) fn default_initializer_witness(
        &self,
        ty: &Ty,
    ) -> Option<mojito_checked::checked::CheckedInitializer> {
        self.refined_bound(self.default_constructed(self.asked(ty)))
            .unwrap_or_default()
            .iter()
            .find_map(|bound| self.nullary_initializer(bound))
            .or_else(|| self.nullary_initializer(LangItem::Defaultable.linked()))
            .map(
                |(trait_name, requirement)| mojito_checked::checked::CheckedInitializer {
                    ty: self.asked(ty),
                    trait_name,
                    requirement: SymbolRef::new(requirement),
                },
            )
    }

    /// Whether `ty` constructs with no arguments (`T()`, `Ts[i]()`, `FT()`):
    /// an archetype through a bound or assumption that declares the nullary
    /// `__init__` ([`Self::bound_default_constructs`]), and any type through
    /// its conformance to the library's `Defaultable`, which the pin asks
    /// of a type it cannot see into.
    pub(super) fn default_constructs(&self, ty: AstType) -> bool {
        let view = self.default_constructed(ty);
        self.refined_bound(view).is_some_and(|bounds| {
            bounds
                .iter()
                .any(|bound| self.bound_default_constructs(bound))
        }) || self.conforms_to(view, LangItem::Defaultable.linked())
    }

    /// What a default construction of `ty` reads its bounds from: `ty`, or its
    /// bounded view when it is an element still a parameter.
    fn default_constructed(&self, ty: AstType) -> AstType {
        self.opaque_element(ty).unwrap_or(ty)
    }

    /// Record `T()` at `span` (`Ts[i]()`, `FT()`) as the construction of
    /// `ty`, which binds `param`, through its nullary initializer's witness
    /// ([`Self::default_initializer_witness`]).
    pub(super) fn record_default_construction(
        &self,
        span: SourceSpan,
        param: &str,
        ty: &Ty,
    ) -> Result<(), TypeError> {
        let initializer = self
            .default_initializer_witness(ty)
            .ok_or_else(|| self.not_default_constructible(param, ty))?;
        self.record_construction(
            span,
            mojito_checked::checked::CheckedConstruction::Initializer(Box::new(initializer)),
        );
        Ok(())
    }

    /// The trait declaring the nullary `__init__` a `bound`-bounded type
    /// constructs through, `bound` itself or a trait it refines, with that
    /// requirement's dispatch symbol: upstream's witness names the trait
    /// declaring the entry (`getParentDecl`).
    fn nullary_initializer(&self, bound: &str) -> Option<(String, String)> {
        let mut seen = Vec::new();
        let mut pending = vec![bound];
        while let Some(name) = pending.pop() {
            if seen.contains(&name) {
                continue;
            }
            seen.push(name);
            let Some(info) = self.traits.get(name) else {
                continue;
            };
            if let Some(init) = info
                .methods
                .get("__init__")
                .and_then(|inits| inits.iter().find(|init| init.arguments.is_empty()))
            {
                return Some((
                    name.to_string(),
                    method_lowered_name(self.ctx, TRAIT_DISPATCH, "__init__", init, None),
                ));
            }
            pending.extend(info.refines.iter().map(String::as_str));
        }
        None
    }

    /// The error for a default construction of `ty`, which binds the
    /// parameter `param`, that [`Self::default_constructs`] refutes.
    pub(super) fn not_default_constructible(&self, param: &str, ty: &Ty) -> TypeError {
        let defaultable = LangItem::Defaultable.linked();
        let view = self.default_constructed(self.asked(ty));
        TypeError::TraitNotSatisfied {
            param: param.to_string(),
            ty: ty.to_string(),
            trait_name: LangItem::Defaultable.name().to_string(),
            reason: self.trait_failure_reason(view, defaultable),
        }
    }

    /// Whether `premise` proves `consequence`, as
    /// [`constraint_implies_by`] decides it, with every trait proving
    /// the traits it refines ([`Self::trait_implies`]).
    pub(super) fn constraint_implies(
        &self,
        premise: &GenericConstraint,
        consequence: &GenericConstraint,
    ) -> bool {
        super::overload_support::constraint_implies_by(
            premise,
            consequence,
            &|available, required| self.trait_implies(available, required),
        )
    }

    /// Whether the trait `available` is `required` or implies it: every trait
    /// refines `AnyType`, beside its declared and built-in refinements. Every
    /// bound implies `!kgen.type`'s, which implies nothing else.
    pub(super) fn trait_implies(&self, available: &str, required: &str) -> bool {
        available == required
            || required == TYPE_OF_ALL_TYPES
            || (available != TYPE_OF_ALL_TYPES
                && (required == "AnyType"
                    || self.trait_refines(available, required)
                    || builtin_trait_implies(available, required)))
    }

    /// Explain the first actionable reason a built-in bound failed. This is
    /// intentionally evidence-oriented: marker traits name the field that
    /// prevents fieldwise synthesis, while operation traits name the operation
    /// promised by the bound.
    pub(super) fn trait_failure_reason(&self, ty: AstType, tr: &str) -> Option<String> {
        let applied = ty.non_pointer_struct(self.ctx)?;
        let name = applied.symbol.as_str();
        let info = self.structs.get(name)?;
        for declared in &info.conforms {
            if declared != tr && !self.trait_refines(declared, tr) {
                continue;
            }
            let Some(condition) = info.conformance_conditions.get(declared) else {
                continue;
            };
            if self
                .conformance_condition(info, &applied.args, condition)
                .is_proven()
            {
                continue;
            }
            if let Ok(compiled) = condition.compiled()
                && let (_, Some(message)) = compiled.condition_and_message()
            {
                return Some(message.to_string());
            }
        }
        let field_failure = |predicate: &dyn Fn(AstType) -> bool| {
            info.fields
                .iter()
                .find(|(_, field_ty)| !predicate(field_ty.handle()))
                .map(|(field, field_ty)| {
                    format!(
                        "field '{field}' has type '{}', which is not {tr}",
                        field_ty.handle().display(self.printer())
                    )
                })
        };
        match tr {
            hashable if hashable == LangItem::Hashable.linked() => {
                let hashes = info.methods.get("__hash__");
                if !info
                    .conforms
                    .iter()
                    .any(|conformance| conformance == hashable)
                {
                    Some(format!(
                        "'{name}' does not declare {} conformance",
                        LangItem::Hashable.name()
                    ))
                } else if hashes.is_none() {
                    field_failure(&|field_ty| self.conforms_to(field_ty, hashable))
                } else {
                    Some(format!(
                        "missing required operation '__hash__(self, mut hasher: Some[{}]) -> None'",
                        LangItem::Hasher.name()
                    ))
                }
            }
            "Copyable" => field_failure(&|field_ty| self.is_copyable(field_ty)),
            "ImplicitlyCopyable" => {
                field_failure(&|field_ty| self.is_implicitly_copyable(field_ty))
            }
            "Deinitable" => field_failure(&|field_ty| self.is_deinitable(field_ty)),
            "Movable" => info
                .conforms
                .iter()
                .any(|conformance| conformance == "Movable")
                .then(|| {
                    "its declared 'Movable' conformance condition evaluates to false".to_string()
                }),
            _ => None,
        }
    }

    /// Whether a value of this type may be **copied** (implicitly duplicated).
    /// Mojo is move-only by default: scalars and the built-in value types are
    /// Copyable, but a `struct` is Copyable only if it declares Copyable/
    /// `ImplicitlyCopyable` conformance **or defines `__copyinit__`**, and a type
    /// parameter only if bounded by Copyable/ImplicitlyCopyable.
    pub(super) fn is_copyable(&self, ty: AstType) -> bool {
        self.conformance(ty, "Copyable").is_proven()
    }

    /// `ImplicitlyCopyable` is stronger than `Copyable`: it means the type can be
    /// copied by the ordinary implicit copy path, not only by an explicit custom
    /// copy constructor. Structs opt in by declaring the marker, and fieldwise
    /// conformance requires all fields to be implicitly copyable.
    pub(super) fn is_implicitly_copyable(&self, ty: AstType) -> bool {
        self.conformance(ty, "ImplicitlyCopyable").is_proven()
    }

    /// Whether a `read` parameter declared with type `declared` borrows its
    /// argument in a register, upstream's `ArgConvention::ImmReg`: a
    /// register-passable type whose destructor is trivial, however the type
    /// copies. The call loads such an argument, with no copy initializer,
    /// before the callee runs, so it reaches no storage a sibling argument
    /// may write.
    pub(super) fn borrowed_in_register(&self, declared: AstType) -> bool {
        !self.memory_only(declared)
            && self.is_trivially(mojito_types::types::TrivialLifecycle::Deinitable, declared)
    }

    /// Every initialized value of a concrete type is movable by default; only
    /// a struct that *declares* a conditional `Movable` conformance whose
    /// predicate fails (commonly `Movable where False`) opts out. A type
    /// parameter is movable only where its bounds prove it, as
    /// `is_deinitable` asks of `Deinitable`: the declaration is checked once
    /// for every instance, an opted-out one included.
    pub(super) fn is_movable(&self, ty: AstType) -> bool {
        self.conformance(ty, "Movable").is_proven()
    }

    /// Whether `ty` conforms to `TrivialRegisterPassable`: a numeric, `Bool`,
    /// `DType`, or SIMD-valued builtin, a struct declaring the conformance, or a
    /// parameter bounded or assumed by it. The general `conforms_to` holds
    /// the trait for every other leaf type, so it cannot be asked.
    pub(super) fn is_trivial_register_passable(&self, ty: AstType) -> bool {
        if let Some(element) = self.opaque_element(ty) {
            return self.is_trivial_register_passable(element);
        }
        let (ctx, required) = (self.ctx, LangItem::TrivialRegisterPassable);
        let conforms = |applied: &StructType| self.struct_conformance_applies(applied, required);
        if ty.is_numeric(ctx) || ty.is_string_literal(ctx) || ty.is_simd_valued(ctx) {
            return true;
        }
        if let Some(applied) = ty.dyn_cast::<StructType>(ctx) {
            // The declared `Pointer` answers through its declaration;
            // without one, upstream's unconditional conformance.
            let undeclared = ty.is_pointer(ctx) && !self.structs.contains_key(&applied.symbol);
            return undeclared || conforms(&applied);
        }
        self.bounded_by(ty, required)
    }

    /// Whether `ty` is a type parameter whose refined bound provides the lang
    /// trait `item`.
    fn bounded_by(&self, ty: AstType, item: LangItem) -> bool {
        ty.type_binder(self.ctx).is_some()
            && self.refined_bound(ty).is_some_and(|bounds| {
                bounds
                    .iter()
                    .any(|bound| self.trait_implies(bound, item.linked()))
            })
    }

    /// Whether `ty` conforms to `RegisterPassable`: a trivially
    /// register-passable type (whose trait refines it), a struct whose
    /// declared conformance holds, or a parameter bounded or assumed by it.
    /// A struct whose conditional conformance does not hold, as upstream
    /// judges it whether or not its arguments are closed, and any other
    /// parameter or abstract type, only might.
    pub(super) fn register_passability(&self, ty: AstType) -> RegisterPassability {
        use RegisterPassability::{Excluded, Possible, Proven};
        if let Some(element) = self.opaque_element(ty) {
            return self.register_passability(element);
        }
        let ctx = self.ctx;
        // An MLIR type upstream holds as a register value.
        let in_register = || {
            ty.isa::<NoneType>(ctx)
                || ty.isa::<StringType>(ctx)
                || ty.isa::<DeferredType>(ctx)
                || ty.isa::<TargetType>(ctx)
                || ty.isa::<GeneratorType>(ctx)
                || ty.isa::<IntLiteralType>(ctx)
                || ty.isa::<FloatLiteralType>(ctx)
        };
        if self.is_trivial_register_passable(ty) || in_register() {
            return Proven;
        }
        if let Some(storage) = ty.dyn_cast::<LiteralStructType>(ctx) {
            return storage.0.iter().fold(Proven, |joined, element| {
                match (joined, self.register_passability(AstType(*element))) {
                    (Excluded, _) | (_, Excluded) => Excluded,
                    (Possible, _) | (_, Possible) => Possible,
                    (Proven, Proven) => Proven,
                }
            });
        }
        if let Some(applied) = ty.non_pointer_struct(ctx) {
            let required = LangItem::RegisterPassable;
            if self.struct_conformance_applies(&applied, required) {
                return Proven;
            }
            let conditional = self.structs.get(&applied.symbol).is_some_and(|info| {
                info.conforms.iter().any(|declared| {
                    self.trait_implies(declared, required.linked())
                        && info.conformance_conditions.contains_key(declared)
                })
            });
            return if conditional { Possible } else { Excluded };
        }
        // A thin function is a bare pointer.
        if self.bounded_by(ty, LangItem::RegisterPassable) || ty.is_thin_callable(ctx) {
            return Proven;
        }
        if ty.isa::<ParamType>(ctx) {
            Possible
        } else {
            Excluded
        }
    }

    /// The `IsTrivially{Movable,Copyable,Deinitable}[T]` predicate: the type
    /// conforms to `TrivialRegisterPassable`, OR the base capability holds AND
    /// the struct's declared hook for the facet
    /// ([`mojito_types::types::trivial_hook_name`]) is `True` at its
    /// arguments, or, where it declares none, the corresponding lifecycle
    /// operation is compiler-generated (no user
    /// `__moveinit__`/`__copyinit__`/`__deinit__` or named destructor for the
    /// queried facet) AND every field is recursively trivial — a bitwise
    /// move/copy or a no-op destructor, matching upstream `std.traits`.
    pub(super) fn is_trivially(
        &self,
        kind: mojito_types::types::TrivialLifecycle,
        ty: AstType,
    ) -> bool {
        let mut visiting = std::collections::HashSet::new();
        self.trivial_lifecycle(kind, ty, &mut visiting)
    }

    fn trivial_lifecycle(
        &self,
        kind: mojito_types::types::TrivialLifecycle,
        ty: AstType,
        visiting: &mut std::collections::HashSet<String>,
    ) -> bool {
        use mojito_types::types::TrivialLifecycle;
        // A `where IsTrivially*[T]` clause on the enclosing body guarantees
        // the facet for the parameter it names.
        if self.has_assumed_conformance(ty, mojito_types::types::trivial_predicate_spelling(kind)) {
            return true;
        }
        // The first upstream disjunct: `conforms_to(T, TrivialRegisterPassable)`.
        // The general `conforms_to` holds the trait for every leaf type, so
        // consult only a declared conformance or a parameter bound;
        // primitives already prove triviality structurally below.
        let ctx = self.ctx;
        let applied = ty.non_pointer_struct(ctx);
        let trp = LangItem::TrivialRegisterPassable;
        let trp_conforms = applied.as_ref().map_or_else(
            || self.bounded_by(ty, trp),
            |applied| self.struct_conformance_applies(applied, trp),
        );
        if trp_conforms {
            return true;
        }
        let base_holds = match kind {
            TrivialLifecycle::Movable => self.is_movable(ty),
            TrivialLifecycle::Copyable => self.is_copyable(ty),
            TrivialLifecycle::Deinitable => self.is_deinitable(ty),
        };
        if !base_holds {
            return false;
        }
        if let Some(element) = ty.dyn_cast::<ComptimeListType>(ctx).map(|list| list.0) {
            return self.trivial_lifecycle(kind, AstType(element), visiting);
        }
        if let Some(elements) = positional_elements(ctx, ty.0) {
            return elements
                .into_iter()
                .all(|element| self.trivial_lifecycle(kind, AstType(element), visiting));
        }
        let Some(applied) = applied else {
            // A type parameter has no structural proof; comptime sites see
            // concrete types after specialization. Scalars, literals,
            // pointers-as-values, and the remaining primitive representations
            // move/copy bitwise and drop as no-ops.
            let open = ty.dyn_cast::<ParamType>(ctx).is_some_and(|archetype| {
                matches!(
                    archetype.0,
                    ParamTypeBody::Binder { .. } | ParamTypeBody::SelfType
                )
            });
            return !open && !ty.isa::<InferType>(ctx);
        };
        let name = applied.symbol.as_str();
        if !visiting.insert(name.to_string()) {
            // A cycle can only occur through indirection; the pointer
            // value itself is trivial.
            return true;
        }
        let instance = (self.structs.get(name)).zip(self.seam.arguments(&applied.args).ok());
        let result = instance.is_some_and(|(info, args)| {
            // A declared hook decides the facet at these arguments.
            if let Some(hook) = info
                .associated
                .get(mojito_types::types::trivial_hook_name(kind))
            {
                return self
                    .struct_member_at(info, &args, hook)
                    .is_ok_and(|value| value.as_bool() == Some(true));
            }
            // Fields are stored at the declaration's parameters;
            // recurse at this instantiation's arguments so a generic
            // payload field answers for the concrete element.
            !user_lifecycle_defeats(info, kind)
                && info.fields.iter().all(|(_, field_ty)| {
                    let field_ty = self.substitute_at(field_ty.handle(), info, &args);
                    self.trivial_lifecycle(kind, field_ty, visiting)
                })
        });
        visiting.remove(name);
        result
    }

    pub(super) fn is_deinitable(&self, ty: AstType) -> bool {
        self.conformance(ty, "Deinitable").is_proven()
    }

    /// Why a value of `ty` the body owns cannot be implicitly destroyed
    /// here, upstream's `getDestructorForType` answering
    /// `unavailable(message)`; `None` when it is `Deinitable`. An archetype
    /// of the body (one of its own type parameters, or an opaque pack
    /// element) is judged under its refined bound, a struct instance by its
    /// `Deinitable` condition under the scope's assumptions. The same
    /// parameter at a concrete call site is the erased-dispatch
    /// spelling of a solved argument, which owes nothing. An associated
    /// projection is not asked yet (R1497).
    pub(super) fn destruction_verdict(&self, ty: AstType) -> Option<Linear> {
        if let Some(element) = self.opaque_element(ty) {
            return self.archetype_verdict(element);
        }
        if let Some(binder) = ty.type_binder(self.ctx) {
            return self
                .is_own_parameter(&binder)
                .then(|| self.archetype_verdict(ty))
                .flatten();
        }
        let applied = ty.non_pointer_struct(self.ctx)?;
        if self.is_deinitable(ty) {
            return None;
        }
        let name = applied.symbol.as_str();
        let info = self.structs.get(name)?;
        Some(Linear {
            message: info.explicit_destroy_message.clone().unwrap_or_else(|| {
                mojito_dialect::declaration::ExplicitDestroyInfo::default_message(name)
            }),
            archetype: false,
            destroy_type: Some(name.to_string()),
        })
    }

    /// [`Self::destruction_verdict`] for an archetype: linear unless its
    /// refined bound proves `Deinitable`, with the message of its first
    /// linear trait ([`Self::linear_trait_message`]).
    pub(super) fn archetype_verdict(&self, ty: AstType) -> Option<Linear> {
        if self.is_deinitable(ty) {
            return None;
        }
        Some(Linear {
            message: self.linear_trait_message(&self.refined_bound(ty).unwrap_or_default()),
            archetype: true,
            destroy_type: None,
        })
    }

    /// The message an archetype bounded by `bounds`, none of which conforms
    /// to `Deinitable`, is abandoned with, upstream's
    /// `getMessageIfTraitIsLinear` over the composition
    /// `canonicalizeTraitCompositionSymbols` closes: every trait it names
    /// with its ancestors and `AnyType`, ordered by symbol path
    /// ([`Self::trait_symbol_path`]), whose first trait's message it is.
    pub(super) fn linear_trait_message(&self, bounds: &[String]) -> String {
        let mut closure: Vec<String> = Vec::new();
        let mut pending: Vec<String> = bounds
            .iter()
            .filter(|bound| *bound != TYPE_OF_ALL_TYPES)
            .cloned()
            .collect();
        if !pending.is_empty() || bounds.is_empty() {
            pending.push("AnyType".to_string());
        }
        while let Some(name) = pending.pop() {
            if closure.contains(&name) {
                continue;
            }
            match self.traits.get(&name) {
                Some(info) => pending.extend(info.refines.iter().cloned()),
                None => pending.extend(
                    lifecycle_trait_parent(&name)
                        .into_iter()
                        .map(str::to_string),
                ),
            }
            closure.push(name);
        }
        closure
            .into_iter()
            .map(|name| (self.trait_symbol_path(&name), name))
            .min()
            .map_or_else(
                || "type conforms to no traits".to_string(),
                |(_, name)| {
                    let shown = name.rsplit('$').next().unwrap_or(&name);
                    format!("unhandled explicitly destroyed type '{shown}'")
                },
            )
    }

    /// The fully qualified symbol path of the trait `name`, upstream's sort
    /// key for a trait composition: its declaring module's path, then its
    /// name. A compiler-known lifecycle trait the bundled library leaves
    /// undeclared roots at its upstream module.
    fn trait_symbol_path(&self, name: &str) -> Vec<String> {
        let shown = name.rsplit('$').next().unwrap_or(name).to_string();
        let mut path = match self.traits.own().get(name) {
            Some(info) => info.module.clone(),
            None => self
                .installed
                .as_ref()
                .and_then(|(installed, _)| {
                    installed.declaring_module(interface::Table::Traits, name)
                })
                .or_else(|| {
                    LIFECYCLE_TRAIT_MODULES
                        .iter()
                        .find(|(lifecycle, _)| *lifecycle == name)
                        .map(|(_, module)| *module)
                })
                .unwrap_or("std")
                .split('.')
                .map(str::to_string)
                .collect(),
        };
        path.push(shown);
        path
    }

    /// Whether a parameter's bounds prove `Deinitable`: the trait itself or
    /// a trait refining it (`TrivialRegisterPassable`).
    pub(super) fn bounds_prove_deinitable(&self, bounds: &[String]) -> bool {
        bounds
            .iter()
            .any(|bound| self.trait_implies(bound, "Deinitable"))
    }

    /// `assumption` is a conditional conformance's premise: a field of a
    /// parameter type the premise makes copyable counts as copyable.
    pub(super) fn struct_copyable_conformance_ok(
        &self,
        name: &str,
        assumption: Option<&GenericConstraint>,
    ) -> bool {
        let Some(info) = self.structs.get(name) else {
            return false;
        };
        info.methods.contains_key("__copyinit__")
            || info.fields.iter().all(|(_, ty)| {
                let ty = ty.handle();
                self.is_copyable_under_assumption(ty, assumption)
                    // The focused checker (no linked prelude) sees a
                    // `List[Int]`/`Tuple[*Ts]` field as an unregistered
                    // nominal spelling; the ordinary capability helper's
                    // compatibility default answers for it.
                    || ty.non_pointer_struct(self.ctx).is_some_and(|applied| {
                        !self.structs.contains_key(&applied.symbol) && self.is_copyable(ty)
                    })
            })
    }

    pub(super) fn struct_implicitly_copyable_conformance_ok(
        &self,
        name: &str,
        assumption: Option<&GenericConstraint>,
    ) -> bool {
        let Some(info) = self.structs.get(name) else {
            return false;
        };
        info.methods.contains_key("__copyinit__")
            || info.fields.iter().all(|(_, ty)| {
                // A field of a parameter's type the conformance's own
                // `where` clause states is implicitly copyable.
                let copies = |ty| self.is_implicitly_copyable_under_assumption(ty, assumption);
                // Private storage (`__RuntimeTuple[*Self.Ts]`, an enum's
                // `__EnumStorage[Self.T, Self.E]`) copies as its elements
                // do, which the conformance's own `where` clause states.
                let storage = || {
                    positional_elements(self.ctx, ty.handle().0)
                        .filter(|_| !ty.handle().isa::<RuntimePackType>(self.ctx))
                };
                copies(ty.handle())
                    || storage()
                        .is_some_and(|elements| elements.into_iter().map(AstType).all(copies))
            })
    }

    /// Whether `ty` is implicitly copyable, or is a parameter whose
    /// implicit copyability a conformance's `where` clause (`assumption`)
    /// states.
    fn is_implicitly_copyable_under_assumption(
        &self,
        ty: AstType,
        assumption: Option<&GenericConstraint>,
    ) -> bool {
        self.is_implicitly_copyable(ty) || self.binder_assumed(ty, "ImplicitlyCopyable", assumption)
    }

    /// The type a struct declaring no `Deinitable` cannot destroy a field of
    /// the type `ty` for: the type parameter `ty` is, unless its bounds prove
    /// `Deinitable` or it is a callable's, whose closure storage destroys as
    /// upstream's does; or a `Tuple` spreading a pack whose bounds do not.
    fn undestroyable_field_type(&self, ty: AstType) -> Option<String> {
        let ctx = self.ctx;
        let undestroyable = |ty: AstType| {
            ty.type_binder_bounds(ctx)
                .is_some_and(|bounds| !self.bounds_prove_deinitable(&bounds))
        };
        if let Some(binder) = ty.unbounded_type_binder(ctx) {
            return undestroyable(ty).then(|| binder.name.trim_start_matches('*').to_string());
        }
        let applied = ty.non_pointer_struct(ctx)?;
        let [PayloadTyArg::Ty(pack)] = applied.args.as_slice() else {
            return None;
        };
        let pack = AstType(*pack);
        let tuple = LangItem::Tuple.linked();
        (mojito_types::types::is_nominal_instance(&applied.symbol, tuple)
            && pack.is_pack_spread(ctx)
            && undestroyable(pack))
        .then(|| ty.display(self.printer()).to_string())
    }

    /// The type argument an instantiation of an associated type's template is
    /// checked with for its type parameter `param`: a parameter of its own,
    /// bounded as `param` is.
    fn placeholder_argument(&self, param: &mojito_ast::ast::TypeParam) -> Result<TyArg, TypeError> {
        let binder = synthetic_binder(&format!("$placeholder:{}", param.name));
        let placeholder = ParamType::get(
            self.ctx,
            ParamTypeBody::Binder {
                binder: PayloadBinder::from_ref(&binder),
                bounds: param.bound_names().map(str::to_string).collect(),
                callable_bound: None,
                trait_param: None,
            },
        );
        held(self.seam.ty(AstType(placeholder.into()))).map(TyArg::Ty)
    }

    /// The conformances an `enum`'s payloads owe, as upstream's declaration
    /// resolution judges each case's payload types: every payload is
    /// `Deinitable`, and is `Copyable` and `ImplicitlyCopyable` when the
    /// enum declares them, each under its declared condition. The first
    /// payload that falls short is reported in upstream's words, ahead of
    /// the storage field's own conformance failure.
    fn check_enum_payload_conformances(
        &self,
        name: &str,
        cases: &[mojito_ast::ast::EnumCase],
        conforms: &[String],
    ) -> Result<(), TypeError> {
        let Some(info) = self.structs.get(name) else {
            return Ok(());
        };
        let Some(storage) = info
            .fields
            .iter()
            .find(|(field, _)| field == "__enum_storage")
            .and_then(|(_, ty)| ty.handle().dyn_cast::<VariantType>(self.ctx))
        else {
            return Ok(());
        };
        let assumption = |tr: &str| {
            info.conformance_conditions
                .get(tr)
                .and_then(|condition| condition.compiled().ok())
        };
        let copyable = conforms
            .iter()
            .filter(|tr| self.trait_implies(tr, "Copyable"))
            .collect::<Vec<_>>();
        let implicitly_copyable = conforms.iter().any(|tr| tr == "ImplicitlyCopyable");
        for (case, alternative) in cases.iter().zip(&storage.0) {
            let alternative = AstType(*alternative);
            let payloads = match case.payload.len() {
                0 => Vec::new(),
                1 => vec![alternative],
                _ => alternative.tuple_elements(self.ctx).unwrap_or_default(),
            };
            for ty in payloads {
                let missing = if !self.is_deinitable(ty) {
                    Some("Deinitable")
                } else if !copyable.is_empty()
                    && !copyable
                        .iter()
                        .any(|tr| self.is_copyable_under_assumption(ty, assumption(tr)))
                {
                    Some("Copyable")
                } else if implicitly_copyable
                    && !self.is_implicitly_copyable_under_assumption(
                        ty,
                        assumption("ImplicitlyCopyable"),
                    )
                {
                    Some("ImplicitlyCopyable")
                } else {
                    None
                };
                if let Some(trait_name) = missing {
                    return Err(TypeError::EnumPayloadNotConforming {
                        case: case.name.clone(),
                        trait_name: trait_name.to_string(),
                        ty: ty.display(self.printer()).to_string(),
                    });
                }
            }
        }
        Ok(())
    }

    /// At a **consuming** position (binding a value to a new place, passing it by
    /// value, returning it, …): a non-Copyable value that is a *place* (names an
    /// existing binding) is being copied — reject it unless it was transferred with
    /// `^` (which is a move, not a place). `context` names the site for the error.
    pub(super) fn check_consuming(
        &self,
        expr: &Expr,
        ty: AstType,
        context: &str,
    ) -> Result<(), TypeError> {
        self.check_consuming_as(expr, ty, context, ConsumeKind::Move)
    }

    /// The arguments an owned `var *args` collector gathers at `positions`
    /// are consumed like a named `var` parameter's: a place is copied into
    /// the pack. A forwarded pack is bound whole, against the collector's
    /// convention. A collector that only reads its elements copies nothing.
    pub(super) fn check_consuming_collected(
        &self,
        owned: bool,
        positions: &[usize],
        args: &[Expr],
        callee: &str,
    ) -> Result<(), TypeError> {
        positions
            .iter()
            .map(|&position| &args[position])
            .filter(|argument| {
                owned && self.designates_place(argument) && self.forwarded_pack(argument).is_none()
            })
            .try_for_each(|argument| {
                let ty = self.infer(argument)?;
                self.check_consuming(argument, ty, &format!("variadic argument to {callee}"))
            })
    }

    pub(super) fn check_consuming_as(
        &self,
        expr: &Expr,
        ty: AstType,
        context: &str,
        kind: ConsumeKind,
    ) -> Result<(), TypeError> {
        // A `^` transfer is an ownership move: gated on `Movable`, so a
        // declared conditional opt-out (`Movable where False`) rejects here.
        // A `deinit` binding is consumption-for-destruction, not a move — a
        // non-Movable value must remain destructible by its own destructor.
        let mut source = expr;
        while let ExprKind::Named { value, .. } = &source.kind {
            source = value;
        }
        if kind == ConsumeKind::Move
            && matches!(source.kind, ExprKind::Transfer(_))
            && !self.is_movable(ty)
        {
            let reason = if ty.type_binder(self.ctx).is_some() {
                "a value of a parameter type transfers only where a bound proves 'Movable'"
            } else {
                "its 'Movable' conformance condition is false"
            };
            return Err(TypeError::TraitNotSatisfied {
                param: context.to_string(),
                ty: ty.display(self.printer()).to_string(),
                trait_name: "Movable".to_string(),
                reason: self
                    .trait_failure_reason(ty, "Movable")
                    .or_else(|| Some(reason.to_string())),
            });
        }
        // A lambda's value is its storage variable, as upstream's
        // `emitClosure` returns it, so taking it copies the storage.
        if matches!(source.kind, ExprKind::Lambda { .. })
            && self.is_closure_storage(ty)
            && !self.is_implicitly_copyable(ty)
        {
            return Err(TypeError::ImplicitCopy {
                ty: ty.display(self.printer()).to_string(),
                context: context.to_string(),
                transferable: true,
                copyable: false,
            });
        }
        // A transfer of a Movable value and a fresh temporary (a call result,
        // a literal, an operator) move freely; a *place* must be Copyable.
        // A place an implicit conversion borrows or reads is no consumed
        // value: the position takes the temporary the conversion builds.
        if self.designates_place(expr) && !self.converted_without_consuming(expr) {
            if !self.is_copyable(ty) {
                return Err(TypeError::NonCopyable {
                    ty: (ty.display(self.printer().eliding_infer_only())).to_string(),
                    context: context.to_string(),
                });
            }
            if !self.is_implicitly_copyable(ty) {
                let transferable = self.is_movable(ty)
                    && super::places::place_path(expr)
                        .is_some_and(|(root, _)| self.is_binding_mutable(root));
                return Err(TypeError::ImplicitCopy {
                    ty: ty.display(self.printer()).to_string(),
                    context: context.to_string(),
                    transferable,
                    copyable: true,
                });
            }
            // A field chain off a compile-time binding is a fresh value its
            // consumer takes, no place a copy is made of.
            let parameter_field = !matches!(expr.kind, ExprKind::Identifier(_))
                && self.is_parameter_read(expr)
                && self.is_materialized_parameter_read(expr);
            if !parameter_field {
                self.record_at(expr.source_span()).copy_place_value_use = true;
            }
            self.consume_parameter_read(expr);
        }
        Ok(())
    }

    /// A compile-time initializer's reference result into a temporary it
    /// builds (`[mk(1), mk(2)][0]`) is upstream's `load_from_mem` of the
    /// referent: its storage is loaded at any `Movable` type, running no
    /// copy or move initializer, and the temporary ends undestroyed
    /// ([`ImplicitOp::LoadNoCopy`]). So is one into a
    /// compile-time binding (`L[1]`) of an initializer `evaluated_below` the
    /// check, a lifted thunk or a parameter expression: the binding is a
    /// parameter attribute, which a thunk anchors in compile-time memory
    /// no drop reaches. A reference result into any other binding and a
    /// field chain of a `Copyable` value are copied out of their owner.
    ///
    /// [`ImplicitOp::LoadNoCopy`]: mojito_checked::checked::ImplicitOp::LoadNoCopy
    pub(super) fn load_compile_time_result(&self, value: &Expr, ty: &Ty, evaluated_below: bool) {
        let span = value.source_span();
        let reference_result = self
            .emitter
            .borrow()
            .get(&span)
            .is_some_and(|facts| facts.reference_result.is_some());
        let projected_from_attribute = match &value.kind {
            ExprKind::Index { object, .. } | ExprKind::MethodCall { object, .. } => {
                !self.designates_place(object)
                    || (evaluated_below
                        && matches!(object.kind, ExprKind::Identifier(_))
                        && self.is_parameter_read(object))
            }
            _ => false,
        };
        if reference_result && projected_from_attribute {
            self.record_at(span).compile_time_load = true;
        } else if reference_result && self.is_copyable(self.asked(ty)) {
            self.copyable_reference_result_reads
                .borrow_mut()
                .insert(span);
        } else if self.designates_place(value) && self.is_copyable(self.asked(ty)) {
            self.record_at(span).copy_place_value_use = true;
        }
    }

    /// Find every `method` required by the given trait `bounds`. Keeping the
    /// full candidate set is important: bounded calls use the same named-argument
    /// binder, generic specialization, overload ranking, and effect selection as
    /// concrete method calls.
    pub(super) fn lookup_bound_methods(
        &self,
        bounds: &[String],
        method: &str,
        argc: usize,
    ) -> Result<Vec<MethodSig>, TypeError> {
        let declared = self.lookup_trait_methods(bounds, method);
        // Current Mojo's `Copyable` trait carries a non-overridable default
        // `copy(self) -> Self`; elaboration synthesizes the concrete method on
        // every conforming struct, and a Copyable-bounded parameter resolves
        // the same contract here.
        if method != "copy"
            || argc != 0
            || !bounds.iter().any(|b| self.trait_implies(b, "Copyable"))
        {
            return Ok(declared);
        }
        let copy = copyable_copy_requirement(self.ctx)?;
        let mut methods = vec![copy];
        for signature in declared {
            if !methods.contains(&signature) {
                methods.push(signature);
            }
        }
        Ok(methods)
    }

    /// The requirements named `method` the given trait `bounds` declare.
    pub(super) fn lookup_trait_methods(&self, bounds: &[String], method: &str) -> Vec<MethodSig> {
        let mut methods = Vec::new();
        for bound in bounds {
            let Some(signatures) = self
                .traits
                .get(bound)
                .and_then(|info| info.methods.get(method))
            else {
                continue;
            };
            for signature in signatures {
                if !methods.contains(signature) {
                    methods.push(signature.clone());
                }
            }
        }
        methods
    }

    /// Find a type-valued associated comptime member required by any of the
    /// given trait bounds. Built-in bounds contribute none.
    pub(super) fn lookup_trait_assoc_type(
        &self,
        bounds: &[String],
        member: &str,
    ) -> Option<Vec<String>> {
        bounds
            .iter()
            .filter_map(|b| self.traits.get(b))
            .find_map(|info| match info.comptime_members.get(member) {
                Some(CtMemberReq::Type { bounds, .. }) => Some(bounds.clone()),
                _ => None,
            })
    }

    /// The bound an archetype is refined to in this scope, upstream's
    /// `maybeRefineParamType`: a type parameter's declared bounds merged
    /// with every trait the scope's assumptions prove it conforms to
    /// (`getTraitBoundFromAssumptions`, `mergeOriginalAndRefinedBounds`),
    /// or an associated projection's (`C.IteratorType[o]`, nested
    /// `C.IteratorType[o].Element`) as the trait declaring it in its base's
    /// refined bound requires them, or a conditional type's (`Int if n > 0
    /// else Float64`) as every trait both its arms conform to. `None` for a
    /// type that is no archetype.
    pub(super) fn refined_bound(&self, ty: AstType) -> Option<Vec<String>> {
        match &ty.dyn_cast::<ParamType>(self.ctx)?.0 {
            ParamTypeBody::Binder { bounds, .. } => {
                let mut refined = bounds.clone();
                for assumed in self.assumed_bounds(ty) {
                    if mojito_types::types::trivial_predicate_name(&assumed).is_none()
                        && !refined.contains(&assumed)
                    {
                        refined.push(assumed);
                    }
                }
                Some(refined)
            }
            ParamTypeBody::Assoc { base, name, .. } => {
                self.lookup_trait_assoc_type(&self.refined_bound(AstType(*base))?, name)
            }
            // A conditional type whose condition is still open is the
            // archetype of every trait both its arms conform to, the join
            // of their metatypes.
            ParamTypeBody::Expr(_) if ty.is_conditional(self.ctx) => {
                let proven: Vec<&str> = self
                    .traits
                    .keys()
                    .chain(
                        mojito_types::conformance::COMPILER_TRAITS
                            .iter()
                            .copied()
                            .filter(|tr| !self.traits.contains_key(tr)),
                    )
                    .filter(|tr| *tr != TYPE_OF_ALL_TYPES && self.conforms_to(ty, tr))
                    .collect();
                Some(self.canonical_trait_set(&proven))
            }
            ParamTypeBody::Expr(_) | ParamTypeBody::SelfType => None,
        }
    }

    /// The refined bound a call on the archetype `ty` records when it
    /// differs from what `ty` spells, upstream's downcast receiver: a type
    /// parameter a scope's assumptions refine, or any associated projection,
    /// whose bound only its declaring trait states. A pack element's bounded
    /// view ([`Checker::opaque_element`]) always records its bound, since no
    /// later phase sees the view: the call's receiver is the dependent
    /// element, which spells none.
    pub(super) fn recorded_refined_bound(&self, ty: AstType) -> Option<Vec<String>> {
        let refined = self.refined_bound(ty)?;
        let spelled = ty.type_binder_bounds(self.ctx).as_ref() == Some(&refined);
        let view = super::comptime_validation::is_pack_element_view(self.ctx, ty);
        (!spelled || view).then_some(refined)
    }

    /// The parameter list of a parameterized associated type required by one of
    /// `bounds`, or `None` if the member is monomorphic or absent.
    pub(super) fn lookup_trait_assoc_params(
        &self,
        bounds: &[String],
        member: &str,
    ) -> Option<Vec<mojito_ast::ast::TypeParam>> {
        bounds
            .iter()
            .filter_map(|b| self.traits.get(b))
            .find_map(|info| match info.comptime_members.get(member) {
                Some(CtMemberReq::Type { params, .. }) if !params.is_empty() => {
                    Some(params.clone())
                }
                _ => None,
            })
    }

    /// The parameterized value requirement `member` of a bound trait
    /// (`comptime get[idx: Int]: Int`): the generator type it declares.
    pub(super) fn lookup_trait_generator(
        &self,
        bounds: &[String],
        member: &str,
    ) -> Option<AstType> {
        bounds
            .iter()
            .filter_map(|b| self.traits.get(b))
            .find_map(|info| match info.comptime_members.get(member) {
                Some(CtMemberReq::Value(ty)) => {
                    (ty.handle().value_generator(self.ctx)).map(|_| ty.handle())
                }
                _ => None,
            })
    }

    /// Find a value-valued associated comptime member required by a bound trait.
    pub(super) fn lookup_trait_assoc_value_ty(
        &self,
        bounds: &[String],
        member: &str,
    ) -> Option<AstType> {
        bounds
            .iter()
            .filter_map(|b| self.traits.get(b))
            .find_map(|info| match info.comptime_members.get(member) {
                Some(CtMemberReq::Value(ty)) => Some(ty.handle()),
                _ => None,
            })
    }

    /// Whether the default of header parameter `param` reads a member of a
    /// struct this program declares that has yet to register it
    /// (`n: K = K.ONE`, or `space: AddressSpace = .generic` read against the
    /// parameter's type): the default waits for that struct's members, as
    /// the pin resolves a declaration's header on demand.
    pub(super) fn reads_unregistered_struct_member(
        &self,
        param: &mojito_ast::ast::TypeParam,
        default: &Expr,
    ) -> bool {
        struct Reads<'a> {
            checker: &'a Checker<'a>,
            contextual: Option<&'a str>,
            found: bool,
        }
        impl mojito_ast::visit::Visitor for Reads<'_> {
            fn visit_expr(&mut self, expr: &Expr) {
                if let ExprKind::Member { object, field } = &expr.kind
                    && let ExprKind::Identifier(base) = &object.kind
                {
                    let owner = if base == mojito_ast::ast::CONTEXTUAL_SENTINEL {
                        self.contextual
                    } else {
                        Some(base.as_str())
                    };
                    self.found |= owner.is_some_and(|owner| {
                        self.checker.declared_structs.contains(owner)
                            && !self.checker.structs.get(owner).is_some_and(|info| {
                                info.associated.contains_key(field)
                                    || info.methods.contains_key(field)
                            })
                    });
                }
            }
        }
        let mut reads = Reads {
            checker: self,
            contextual: binder_type_name(param),
            found: false,
        };
        mojito_ast::visit::walk_expr(&mut reads, default);
        reads.found
    }

    /// How the struct type `ty`, the application `applied`, conforms to `tr`,
    /// by the rule [`struct_trait_rule`] names. A lifecycle trait answers by
    /// its declared conformance where the struct declares one, and otherwise
    /// as its synthesized members decide: a struct copies through its copy
    /// initializer, and moves and destroys unless it declares otherwise.
    fn struct_trait_conformance(&self, ty: AstType, applied: &StructType, tr: &str) -> Conformance {
        let ctx = self.ctx;
        let (name, args) = (applied.symbol.as_str(), applied.args.as_slice());
        match struct_trait_rule(tr, self.traits.contains_key(tr)) {
            StructTraitRule::Always => Conformance::Proven,
            StructTraitRule::Declared => self.struct_conformance(name, args, tr),
            // A struct not registered here (the focused checker's unlinked
            // nominal spelling) keeps the compatibility answer.
            StructTraitRule::Lifecycle => match (tr, self.structs.get(name)) {
                ("ImplicitlyCopyable", None) => (ty.list_element(ctx).is_none()
                    && ty.dict_elements(ctx).is_none()
                    && ty.set_element(ctx).is_none()
                    && ty.optional_element(ctx).is_none()
                    && ty.array_element(ctx).is_none()
                    && ty.owned_pointer_element(ctx).is_none())
                .into(),
                // A conditional conformance's condition decides at the
                // instance: its fields were checked under that condition at
                // the declaration. An unconditional one holds fieldwise.
                ("ImplicitlyCopyable", Some(info)) => info
                    .conforms
                    .iter()
                    .filter(|declared| self.trait_implies(declared, tr))
                    .map(|declared| match info.conformance_conditions.get(declared) {
                        Some(condition) => self.conformance_condition(info, args, condition),
                        None => self
                            .struct_implicitly_copyable_conformance_ok(name, None)
                            .into(),
                    })
                    .fold(Conformance::Refuted, Conformance::or),
                // A declared Copyable-family conformance is the contract and
                // its condition decides: `Array[T]` declares `Copyable where
                // conforms_to(T, Copyable)` beside a where-gated copy
                // initializer, so the initializer's presence alone proves
                // nothing. Only a struct declaring no such conformance
                // answers by its copy initializer.
                ("Copyable", Some(info)) => {
                    let mut declared = info
                        .conforms
                        .iter()
                        .filter(|declared| self.trait_implies(declared, tr))
                        .peekable();
                    if declared.peek().is_some() {
                        declared
                            .map(|declared| self.declared_conformance(info, args, declared))
                            .fold(Conformance::Refuted, Conformance::or)
                    } else {
                        info.methods.contains_key("__copyinit__").into()
                    }
                }
                ("Movable" | "Deinitable", Some(info))
                    if info.conforms.iter().any(|declared| declared == tr) =>
                {
                    self.struct_conformance(name, args, tr)
                }
                ("Copyable" | "Movable" | "Deinitable", _) => Conformance::Proven,
                _ => self.struct_conformance(name, args, tr),
            },
        }
    }

    /// How the archetype `ty` — a type parameter, or an associated
    /// projection off one — conforms to `tr`: proven where its bounds
    /// provide the trait, and unknown otherwise, as upstream answers an
    /// archetype. A `!kgen.type` binder conforms to no trait, and a closure
    /// parameter, or a binder a trait's own requirement bounds, moves and
    /// destroys as upstream's closure storage and trait archetype do.
    fn archetype_conformance(&self, ty: AstType, tr: &str) -> Conformance {
        if let Some(ParamType(ParamTypeBody::Binder {
            binder,
            bounds,
            callable_bound,
            trait_param,
        })) = ty.dyn_cast(self.ctx).as_deref()
        {
            if matches!(bounds.as_slice(), [only] if only == TYPE_OF_ALL_TYPES) {
                return Conformance::Refuted;
            }
            let lifecycle = match tr {
                "AnyType" => true,
                "Movable" => callable_bound.is_some(),
                "Deinitable" => {
                    callable_bound.is_some()
                        || trait_param.is_some()
                        || binder.reference().is_ok_and(|binder| {
                            self.trait_bounded_binders.borrow().contains_key(&binder.id)
                        })
                }
                _ => false,
            };
            if lifecycle {
                return Conformance::Proven;
            }
        }
        let provided = self
            .refined_bound(ty)
            .is_some_and(|bounds| bounds.iter().any(|bound| self.trait_implies(bound, tr)));
        if provided {
            Conformance::Proven
        } else {
            Conformance::Unknown
        }
    }

    /// How the struct's declared conformance `declared` holds under `args`:
    /// unconditionally, or as its condition does.
    fn declared_conformance(
        &self,
        info: &StructInfo,
        args: &[PayloadTyArg],
        declared: &str,
    ) -> Conformance {
        info.conformance_conditions
            .get(declared)
            .map_or(Conformance::Proven, |condition| {
                self.conformance_condition(info, args, condition)
            })
    }

    /// A trait's parameterized value requirement as the generator type it
    /// declares: its whole declared list classified under `Trait.member`,
    /// origin binders in place as on a struct's parameterized value member,
    /// beside its `result`.
    fn generator_requirement(
        &self,
        member: &TraitComptime,
        params: &TableParams,
        result: &TableType,
    ) -> Result<(CtMemberReq, Vec<GenericConstraint>), TypeError> {
        // The requirement's `where` clauses close its parameter list, as a
        // generic alias's do, so an application through a bound checks them.
        // They compile with its own binders open.
        let compiled = self.member_clauses(params, &member.where_clauses)?;
        let mut list = params.list(self.ctx);
        let last = list.generator().decls.last();
        if last.is_some_and(|last| !matches!(last, DeclExtra::Origin { .. })) {
            let last = list.len() - 1;
            for clause in &compiled {
                list.constrain(last, held(self.seam.clause(clause))?);
            }
        }
        let body = body_of(self.ctx, result.handle().0).map_err(param_error)?;
        let requirement = AstType(list.closed_over(self.ctx, body));
        let requirement = self.table_row(requirement)?;
        Ok((CtMemberReq::Value(requirement), compiled))
    }

    /// The `Copyable` table of a struct whose declared conformances reach
    /// it: the `copy` default the trait declares, as the struct's own or
    /// synthesized `copy` satisfies it. `Copyable` declares no requirement
    /// here, so `verify_conformance` records no table of its own for it.
    fn copyable_witness_table(
        &self,
        name: &str,
        conforms: &[String],
    ) -> Result<Option<WitnessTable>, TypeError> {
        if !conforms.iter().any(|tr| self.trait_implies(tr, "Copyable")) {
            return Ok(None);
        }
        let requirement = copyable_copy_requirement(self.ctx)?;
        let own = self
            .structs
            .get(name)
            .and_then(|info| info.methods.get("copy"))
            .and_then(|copies| {
                copies
                    .iter()
                    .find(|got| got.has_self && got.arguments.is_empty())
            });
        Ok(own.map(|got| WitnessTable {
            trait_name: "Copyable".to_string(),
            witnesses: vec![Witness {
                requirement: method_lowered_name(
                    self.ctx,
                    TRAIT_DISPATCH,
                    "copy",
                    &requirement,
                    None,
                ),
                member: qualified_method_symbol(name, "copy", got.overload.as_deref()),
            }],
        }))
    }

    /// `type_params` with every default left out that selects only after
    /// the method signatures: one applying a function (`_mlir_value: T =
    /// f()`), or one naming a module type alias of this program yet to register
    /// (`S: HasherBuilder = DefaultHashBuilder[DefaultHasher]` while it waits
    /// for `SIMD`'s initializers). `None` when no default does.
    fn deferred_defaults(
        &self,
        type_params: &[mojito_ast::ast::TypeParam],
    ) -> Option<Vec<mojito_ast::ast::TypeParam>> {
        let defers = |param: &mojito_ast::ast::TypeParam| {
            param.default.as_ref().is_some_and(|default| {
                matches!(
                    default.kind,
                    ExprKind::Call { .. } | ExprKind::MethodCall { .. } | ExprKind::Invoke { .. }
                ) || names_read(default).iter().any(|name| {
                    self.declared_aliases.contains(name)
                        && !self.comptime_aliases.registered(name)
                        && self.module_constant_value(name).is_none()
                }) || self.reads_unregistered_struct_member(param, default)
            })
        };
        type_params.iter().any(defers).then(|| {
            type_params
                .iter()
                .map(|param| mojito_ast::ast::TypeParam {
                    default: if defers(param) {
                        None
                    } else {
                        param.default.clone()
                    },
                    ..param.clone()
                })
                .collect()
        })
    }

    /// Whether the implicit conversion recorded at `expr` builds its result
    /// without consuming the source, borrowing it through a `ref [origin]`
    /// parameter (a view) or reading it in place, as upstream passes a
    /// `read` or `ref` source to the `@implicit` initializer and binds the
    /// position to the initializer's result.
    fn converted_without_consuming(&self, expr: &Expr) -> bool {
        self.has_fact(&expr.source_span(), |facts| {
            facts
                .implicit_conversion
                .as_deref()
                .is_some_and(|conversion| {
                    conversion.source != mojito_checked::checked::ConversionSource::Owned
                })
        })
    }

    /// The error for a conformance entry that is no name: the error its
    /// evaluation gives, or the type it names, which is no trait.
    fn non_trait_entry_error(&self, entry: &Expr) -> TypeError {
        match self.ty_from_anno(entry) {
            Ok(ty) => TypeError::UnknownTrait(self.spelled_type(ty)),
            Err(error) => error,
        }
    }
}

/// Whether the declared trait `candidate` refines `required`, directly or
/// through its parents (`Comparable` refines `Equatable`).
pub(super) fn refines_trait(
    traits: &declaration_table::DeclarationTable<TraitInfo>,
    candidate: &str,
    required: &str,
) -> bool {
    mojito_types::conformance::refines(
        &|name| {
            traits
                .get(name)
                .map(|info| std::borrow::Cow::Borrowed(info.refines.as_slice()))
        },
        candidate,
        required,
    )
}

/// The upstream modules declaring the compiler-known lifecycle traits,
/// which the bundled library leaves undeclared.
const LIFECYCLE_TRAIT_MODULES: &[(&str, &str)] = &[
    ("AnyType", "std.traits.anytype"),
    ("Movable", "std.traits.movable"),
    ("Copyable", "std.traits.copyable"),
    ("ImplicitlyCopyable", "std.traits.copyable"),
    ("Deinitable", "std.traits.deinitable"),
];

/// The parent upstream's `std.traits` declares for the compiler-known
/// lifecycle trait `name`.
fn lifecycle_trait_parent(name: &str) -> Option<&'static str> {
    match name {
        "ImplicitlyCopyable" => Some("Copyable"),
        "Copyable" => Some("Movable"),
        _ => None,
    }
}

/// The symbol path upstream roots a module's declarations at: a bundled
/// library module's dotted name (`std.builtin.comparable`), any other
/// module's file stem, as the entry module's is.
fn module_symbol_path(stamped: Option<&str>) -> Vec<String> {
    let Some(stamped) = stamped else {
        return vec!["__main__".to_string()];
    };
    let source = stamped.split('$').next().unwrap_or(stamped);
    let relative = super::overload_support::library_relative(source);
    let path = std::path::Path::new(relative.as_ref());
    if !super::overload_support::is_bundled_module_source(Some(source)) {
        return path
            .file_stem()
            .map_or_default(|stem| vec![stem.to_string_lossy().into_owned()]);
    }
    let mut segments: Vec<String> = path
        .with_extension("")
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect();
    if segments.last().is_some_and(|last| last == "__init__") {
        segments.pop();
    }
    segments
}

/// Whether the compiler-known `name` is `AnyType` or a lifecycle trait,
/// which a declared trait may refine as upstream's `std.traits` declares
/// them: none has a member a refinement inherits, and the conformance
/// rules answer each through the refinement.
fn is_lifecycle_trait(name: &str) -> bool {
    matches!(
        name,
        "AnyType" | "Movable" | "Copyable" | "ImplicitlyCopyable" | "Deinitable"
    )
}

/// Origin parameters a method body writes through via a parametric-mut ref
/// field subscript (`self.<field>[...] = v` / `+=`). The scan is syntactic
/// and complete for the accepted subset: only the direct self-rooted field
/// subscript form is a legal write target through such a field (alias forms
/// stay rejected by the reborrow rules), so no checked facts are needed.
/// Whether the parameterized value member over `params` whose body is
/// `body` witnesses the generator-typed requirement `expected`: the
/// generator it declares converts to it ([`generator_converts`]), and a
/// literal body takes the requirement's result type, as upstream's
/// generator conversion converts the body (`comptime get[idx: Int] = 8`
/// for `comptime get[idx: Int]: Int`).
fn generator_witnesses(
    seam: &Seam<'_>,
    params: &TableParams,
    body: &ParamExpr,
    expected: AstType,
) -> Result<bool, TypeError> {
    let ctx = seam.ctx();
    let actual = mojito_types::ct::GeneratorValue {
        params: held(seam.declared(params.handle()))?,
        body: body.clone(),
    }
    .ty();
    let Ok(actual) = seam.handle(&actual) else {
        return Ok(false);
    };
    let Some(value) = body.as_constant() else {
        return Ok(actual.generator_converts(ctx, expected));
    };
    let Some((required, actual)) = (expected.value_generator(ctx)).zip(actual.value_generator(ctx))
    else {
        return Ok(false);
    };
    let Ok(result) = mojito_dialect::kgen::param::generator::yielded(ctx, required.body) else {
        return Ok(false);
    };
    let params = params.generator(ctx);
    let result = rebind_generator_result(
        ctx,
        result,
        &DeclaredParams::new(ctx, &required),
        &DeclaredParams::new(ctx, &params),
    );
    Ok(same_signature(ctx, &required, &actual)
        && (value.clone())
            .materialize_as(&held(seam.ty(AstType(result)))?)
            .is_some())
}

/// The outer checker scope saved while a struct's members resolve at the
/// struct's own type parameters; restored by `Checker::exit_struct_scope`.
pub(super) struct SavedStructScope {
    type_params: Vec<mojito_ast::ast::TypeParam>,
    params: TableParams,
    self_params: TableParams,
    self_ty: Option<TableType>,
    bundled_stdlib: bool,
    enum_declaration: bool,
}

/// The method names `declaration` declares, in first-occurrence order.
/// Reject a trait the conformance list both lists and opts out of with
/// `not`, or opts out of twice, judging the entries by the traits they
/// resolve to, as upstream does: an imported name and a module-qualified
/// spelling of one trait are one trait, and a listed `Trait where False` is
/// listed, not opted out. The rules apply in source order, each at the
/// entry that completes the conflict.
fn check_opted_out_conformances(declaration: &StructDeclaration<'_>) -> Result<(), TypeError> {
    let mut listed: Vec<&str> = Vec::new();
    let mut opted: Vec<&str> = Vec::new();
    for entry in declaration.conforms {
        let Some(trait_name) = entry.identifier() else {
            continue;
        };
        let shown = || declared_trait_name(trait_name).to_string();
        let opts_out = declaration
            .conformance_opt_outs
            .iter()
            .any(|&(start, end)| start <= entry.span.0 && entry.span.1 <= end);
        if opts_out && opted.contains(&trait_name) {
            return Err(TypeError::ConformanceOptedOutTwice(shown()));
        }
        let (own, other) = if opts_out {
            (&mut opted, &listed)
        } else {
            (&mut listed, &opted)
        };
        if other.contains(&trait_name) {
            return Err(TypeError::ConformanceListedAndOptedOut(shown()));
        }
        own.push(trait_name);
    }
    Ok(())
}

/// A trait's name as its declaration spells it, without the module path
/// linking qualifies it with.
fn declared_trait_name(name: &str) -> &str {
    name.rsplit('$').next().unwrap_or(name)
}

fn method_groups<'a>(declaration: &StructDeclaration<'a>) -> Vec<&'a str> {
    let mut groups: Vec<&str> = Vec::new();
    for m in declaration.methods {
        let method_name = lifecycle_method_name(m);
        if !groups.contains(&method_name) {
            groups.push(method_name);
        }
    }
    groups
}

/// The resolved field types of one struct declaration: its fields, their
/// origin-binder arguments, and the callable conformance.
type StructFieldTypes = (
    Vec<(String, TableType)>,
    HashMap<String, Vec<(u32, u32)>>,
    Option<TableType>,
);

/// Whether a default is a literal, or a negated numeric one: an expression
/// that names nothing, so a trait requirement and its witness mean the same
/// value by the same spelling.
pub(super) fn literal_default(default: &mojito_ast::ast::Expr) -> bool {
    use mojito_ast::ast::{ExprKind, PrefixOp};
    match &default.kind {
        ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Bool(_) | ExprKind::Str(_) => true,
        ExprKind::None => true,
        ExprKind::Prefix(PrefixOp::Neg | PrefixOp::Pos, operand) => {
            matches!(operand.kind, ExprKind::Int(_) | ExprKind::Float(_))
        }
        _ => false,
    }
}

/// The name a binder's declared type is: its value type's name, bare or
/// applied (`w: W`, `t: T[1]`), else its lone bound when it has no value
/// type. `None` for any other value type (`Self`, a member, a call).
pub(super) fn binder_type_name(param: &mojito_ast::ast::TypeParam) -> Option<&str> {
    let Some(value_type) = param.value_type.as_ref().filter(|ty| !ty.is_sentinel()) else {
        return param.lone_bound();
    };
    match &value_type.kind {
        ExprKind::Identifier(name) => Some(name.as_str()),
        _ => value_type.bracket_application().map(|(name, _)| name),
    }
    .filter(|name| *name != "Self")
}

/// `Copyable`'s non-overridable `copy(self) -> Self` default: the
/// requirement a call through the bound dispatches and its table records.
fn copyable_copy_requirement(ctx: &Context) -> Result<MethodSig, TypeError> {
    MethodSig::intrinsic(ctx, vec![], Ty::self_type())
}

/// A requirement's default as the attribute its signature holds, as an
/// ordinary method's: a literal as its constant, any other default as
/// evaluated, which the requirement's declaration lowers over its trait's
/// `_Self` and its own binders, and a call through the bound leaving the
/// slot out runs under the receiver's type and the call's arguments.
fn requirement_default(default: &mojito_ast::ast::Expr) -> SignatureDefault {
    mojito_dialect::declaration::CheckedConst::from_expr(default)
        .map_or(SignatureDefault::Evaluated, SignatureDefault::Constant)
}

/// Whether the struct declares the lifecycle member a trivial `kind` rules
/// out: a user move, copy, or destroy.
fn user_lifecycle_defeats(info: &StructInfo, kind: mojito_types::types::TrivialLifecycle) -> bool {
    use mojito_types::types::TrivialLifecycle;
    match kind {
        TrivialLifecycle::Movable => info.methods.contains_key("__moveinit__"),
        TrivialLifecycle::Copyable => info.methods.contains_key("__copyinit__"),
        // A named destructor (`def close(deinit self)`) is a consuming
        // method beside the compiler-generated `__del__`, which stays
        // trivial, as the pin reads `MaybeUninit`'s.
        TrivialLifecycle::Deinitable => info.methods.contains_key("__deinit__"),
    }
}

/// The struct's declared conformances, in declaration order, each with its
/// compiled condition (`Bool(true)` when it states none). One whose condition
/// did not compile proves nothing, so it is left out.
fn declared_conformances(info: &StructInfo) -> Vec<mojito_dialect::declaration::StructConformance> {
    info.conforms
        .iter()
        .filter_map(|declared| {
            let condition = match info.conformance_conditions.get(declared) {
                Some(condition) => condition.compiled().ok()?.clone(),
                None => GenericConstraint::Bool(true),
            };
            Some(mojito_dialect::declaration::StructConformance {
                trait_name: declared.clone(),
                conditions: vec![condition],
            })
        })
        .collect()
}

/// The declaration name owning trait `trait_name`'s `comptime` member
/// `member`'s parameters.
fn requirement_owner(trait_name: &str, member: &str) -> String {
    format!("{}.{member}", binder_owner(trait_name))
}

/// The owner of the binders [`requirement_owner`]'s declaration classifies.
fn requirement_binder_owner(trait_name: &str, member: &str) -> String {
    binder_owner(&requirement_owner(trait_name, member))
}

/// The reason `not trait_name else "reason"` gives, read back from its
/// `trait_name where (False, "reason")` condition, as upstream attaches it
/// to the conformance it synthesizes.
fn opt_out_reason(
    conditions: &[(mojito_ast::ast::Expr, mojito_ast::ast::Expr)],
    trait_name: &str,
) -> Option<String> {
    conditions
        .iter()
        .filter(|(entry, _)| entry.identifier() == Some(trait_name))
        .find_map(|(_, condition)| condition.never_condition_reason().map(str::to_string))
}

impl Checker<'_> {
    /// Whether a parameter of `params` has a default its struct type is yet to
    /// convert ([`unconverted_struct_default`]).
    fn awaits_struct_default(&self, params: &TableParams) -> bool {
        let params = params.generator(self.ctx);
        (DeclaredParams::new(self.ctx, &params).params().iter())
            .any(|param| unconverted_struct_default(self.ctx, param))
    }

    /// The one parameter `_Self` the scope of trait `name` declares.
    pub(super) fn trait_self_params(&self, name: &str) -> TableParams {
        use mojito_dialect::declaration::TraitDeclaration;
        let binder = TraitDeclaration::self_binder(name).binder();
        let mut list = ParamList::new(self.ctx);
        let bounds = vec![name.to_string()];
        list.declare(Parameter::of_type(self.ctx, &binder, bounds));
        TableParams::of(self.ctx, list)
    }
}

/// Whether `param` is a value parameter whose default is a value of another
/// type than its declared struct type, which an `@implicit` constructor
/// converts once it classifies.
fn unconverted_struct_default(ctx: &Context, param: &DeclaredParam<'_>) -> bool {
    let PogDefault::Value(default) = param.pog.default else {
        return false;
    };
    let ty = AstType(param.input);
    let found = AstType(default.get(ctx).ty);
    param.is_value()
        && ty.isa::<StructType>(ctx)
        && !found
            .erase_origins(ctx)
            .is_equal_canon(ctx, ty.erase_origins(ctx))
}

/// The mutability an origin rooted at the receiver of the requirement
/// `req_sig` has in its signature ([`super::scopes::signature_argument_mutabilities`]).
fn requirement_receiver(req_sig: &MethodSig) -> HashMap<String, OriginMutSlot> {
    super::scopes::signature_argument_mutabilities([("self", req_sig.self_convention)])
}
