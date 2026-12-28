//! Compile-time evaluation and generic-constraint compilation/evaluation
//! for the checker: `comptime`-int folding, associated-const evaluation,
//! and `where`-clause constraint lowering and checking.
//! Extracted from `checker.rs`; see `docs/symbol-map.md`.

use super::scopes::ScopeValue;

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::{ParamArg, multi_subscript_param_args, subscript_param_args};
use mojito_ast::call::Unbound;
use mojito_ast::lang_items::LangItem;
use mojito_dialect::kgen::param::PayloadBinder;
use mojito_dialect::kgen::types::{
    DeferredType, FuncType, ParamListType, ParamType, ParamTypeBody, StringType,
    StructType as LiteralStructType, TargetType, TypeType, VariantType,
};
use mojito_dialect::lit::types::{OriginType, StructType, TraitType};
use mojito_dialect::mojito::{IndexType, InferType};
use mojito_dialect::pop::types::{FloatLiteralType, IntLiteralType};
use mojito_dialect::types::PayloadTyArg;
use mojito_symbol::symbol::OverloadLookup;
use mojito_types::conformance::Conformance;
use mojito_types::param_expr::fold::comparison_holds;
use mojito_types::symbol_ref::SymbolRef;

/// The reason a constraint neither proven nor disproven fails with, as
/// upstream reports an undischarged proposition.
pub(super) const LACKING_EVIDENCE: &str = "lacking evidence to prove correctness; ";

/// The type parameter `binder` whose bounds are `bounds`.
pub(super) fn type_parameter_handle(
    ctx: &Context,
    binder: &ParamRef,
    bounds: Vec<String>,
) -> TypeHandle {
    ParamType::get(
        ctx,
        ParamTypeBody::Binder {
            binder: PayloadBinder::from_ref(binder),
            bounds,
            callable_bound: None,
            trait_param: None,
        },
    )
    .into()
}

/// Whether a module constant folded to `value` is that attribute wherever
/// a body reads it: a closed parameter argument, a string, an untyped
/// MLIR attribute, or a target attribute.
pub(super) fn is_module_constant_attribute(value: &CtValue) -> bool {
    value.is_folded_parameter_argument()
        || matches!(
            value,
            CtValue::Str(_) | CtValue::MlirAttr(_) | CtValue::KgenTarget(_)
        )
        || (matches!(value, CtValue::FuncSymbol(_))
            && !mojito_types::types::ct_value_is_symbolic(value))
}

/// The literal conversion a whitespace-free bracketed attribute spells,
/// `#pop.int_literal_convert<v> : T` or `#pop<float_literal_convert<v>> : T`
/// over a literal `v` and a `!kgen.simd` type `T`.
pub(super) fn literal_convert_op(shape: &str) -> Option<ParamOp> {
    match shape {
        "#pop.int_literal_convert<{}>:{}" => Some(ParamOp::IntLiteralConvert),
        "#pop<float_literal_convert<{}>>:{}" => Some(ParamOp::FloatLiteralConvert),
        _ => None,
    }
}

/// Why a declaration's body did not lower as a type template
/// ([`Checker::lower_parameterized_member`]).
pub(super) enum MemberBodyError {
    /// The body evaluated to a value: it is a value body.
    NotAType,
    /// The body did not evaluate at all, for this reason.
    Failed(TypeError),
}

impl MemberBodyError {
    /// The error a declaration that requires a type reports.
    pub(super) fn into_error(self) -> TypeError {
        match self {
            Self::NotAType => not_a_type("type annotation"),
            Self::Failed(error) => error,
        }
    }
}

impl Checker<'_> {
    /// Fold the closed top-level constant `statement` declares, with the
    /// one parameter-expression builder: an integer literal into the
    /// module's constants and the program's table every symbol speller
    /// reads, an `Int`-annotated one as its `Int` into the module's values
    /// and that table, a `SIMD`-annotated one as that `SIMD` value into the
    /// module's values, any other attribute into the module's values, and a
    /// literal as its initializer. One that reads a declaration not yet
    /// registered builds in the declaration pass instead. Every table it
    /// writes is keyed by the constant, so a fold typed again overwrites
    /// the last one's entries.
    pub(super) fn fold_module_constant(&mut self, statement: &Stmt) {
        let StmtKind::Comptime {
            name,
            type_params,
            ty,
            value,
            ..
        } = &statement.kind
        else {
            return;
        };
        if !type_params.is_empty() || self.module_trait_constants.contains(name) {
            return;
        }
        let ty = ty.as_ref().filter(|annotation| !annotation.is_sentinel());
        // A `SIMD` annotation converts a scalar initializer to its
        // dtype, splatting it across the lanes, as `SIMD`'s implicit
        // scalar constructor does: `comptime Q: UInt8 = 5` is the
        // `UInt8`, whose operators wrap to its width.
        if let Some(annotation) = ty
            && let Some(vector) = self
                .closed_module_constant(value)
                .and_then(|scalar| self.splat_at_annotation(&scalar, annotation))
        {
            self.module_values.insert(name.clone(), vector);
            return;
        }
        match self.closed_module_constant(value) {
            // An `Int` annotation converts the literal: the constant is
            // the `Int`, which every compile-time read folds with `Int`'s
            // operators, while its number still spells the parameter.
            Some(CtValue::IntLiteral(constant))
                if self.annotates_int(ty)
                    && let Some(int) = constant.to_i64() =>
            {
                self.module_values.insert(name.clone(), CtValue::Int(int));
                std::sync::Arc::make_mut(&mut self.program_constants)
                    .declare(name.clone(), constant);
            }
            Some(CtValue::IntLiteral(constant)) => {
                self.comptimes.insert(name.clone(), constant.clone());
                std::sync::Arc::make_mut(&mut self.program_constants)
                    .declare(name.clone(), constant);
            }
            // A `String` annotation converts a string literal at the
            // declaration: the constant is the `String`, not the literal.
            _ if super::traits::literal_default(value) && !self.annotates_string(ty) => {
                self.comptime_literals.insert(name.clone(), value.clone());
            }
            Some(folded) => {
                self.module_values.insert(name.clone(), folded);
            }
            None => {}
        }
    }

    /// `scalar` converted to `annotation`, a `SIMD` type of any width, and
    /// splat across its lanes. `None` for any other annotation or value,
    /// and for `Int`, `UInt`, and `Float64`, whose constants keep their host
    /// value ([`has_host_scalar_value`]).
    ///
    /// [`has_host_scalar_value`]: mojito_types::types::has_host_scalar_value
    fn splat_at_annotation(&self, scalar: &CtValue, annotation: &Expr) -> Option<CtValue> {
        let ty = self
            .emit_expr_type(annotation)
            .ok()
            .map(|ty| ty.handle())
            .filter(|ty| !ty.has_host_scalar_value(self.ctx))?;
        let (dtype, width) = ty.simd_shape(self.ctx)?;
        let width = usize::try_from(width).ok()?;
        mojito_types::ct::simd_construction_lanes(dtype, width, std::slice::from_ref(scalar))
            .ok()
            .map(|lanes| CtValue::Simd { dtype, lanes })
    }

    /// Whether `annotation` declares a constant `Int`.
    pub(super) fn annotates_int(&self, annotation: Option<&Expr>) -> bool {
        annotation
            .and_then(|annotation| self.emit_expr_type(annotation).ok())
            .is_some_and(|declared| declared.handle().is_int(self.ctx))
    }

    /// Whether `annotation` declares a constant `String`.
    pub(super) fn annotates_string(&self, annotation: Option<&Expr>) -> bool {
        annotation
            .and_then(|annotation| self.emit_expr_type(annotation).ok())
            .is_some_and(|declared| declared.handle().is_nominal_string(self.ctx))
    }

    /// The dtype and width of `annotation` when it names a vector of more
    /// than one lane.
    pub(super) fn vector_annotation(
        &self,
        annotation: &Expr,
    ) -> Option<(mojito_ast::ast::Dtype, usize)> {
        let ty = self.emit_expr_type(annotation).ok()?.handle();
        let (dtype, width) = ty.simd_shape(self.ctx)?;
        usize::try_from(width)
            .ok()
            .filter(|width| *width > 1)
            .map(|width| (dtype, width))
    }

    /// The attribute a closed module constant's initializer folds to
    /// (`3 + 1 if 3 > 2 else 0`, `Int32(4)`, `(1, 2)`, `"buf" + "fer"`), by
    /// the one builder, a call of a builtin callable included
    /// (`SIMD[DType.int32, 2](from_int=5)`), as the pin folds one. `None`
    /// for an initializer that applies any other callable, reads a
    /// declaration not yet registered, or names a type.
    pub(super) fn closed_module_constant(&self, value: &Expr) -> Option<CtValue> {
        self.fold_ct(value, Recording::Silent)
            .map_or_else(
                |_| {
                    let _lifting = self.lifting_position();
                    self.compile_dependent_ct_expr(value).ok()
                },
                Some,
            )?
            .as_constant()
            .filter(|value| is_module_constant_attribute(value))
            .cloned()
    }

    /// Classify a comptime-member annotation. In Mojo terms, `comptime
    /// count: Int` requires an integer compile-time value, while `comptime
    /// Element: AnyType` requires a type-valued member whose type conforms
    /// to `AnyType`. Either may take parameters (`comptime get[idx: Int]:
    /// Int`), as upstream's alias declaration does.
    pub(super) fn ct_member_req_from_anno(
        &self,
        params: &[mojito_ast::ast::TypeParam],
        annotation: &Expr,
    ) -> Result<CtMemberReq, TypeError> {
        // A trait or an `&` composition of traits declares a type member
        // bounded by each trait, as upstream's `AnyTrait` value of `&` is.
        if let Some(value) = self.trait_value(annotation) {
            return Ok(CtMemberReq::Type {
                bounds: value?.traits,
                params: params.to_vec(),
            });
        }
        // Upstream's `!kgen.type` admits every type, so it declares a type
        // member bounded by the type of all types, which implies no trait.
        let declared = self.emit_expr_type(annotation)?;
        if declared.handle().isa::<TypeType>(self.ctx) {
            return Ok(CtMemberReq::Type {
                bounds: vec![mojito_types::types::TYPE_OF_ALL_TYPES.to_string()],
                params: params.to_vec(),
            });
        }
        Ok(CtMemberReq::Value(declared))
    }

    /// The `comptime` members a struct registers, each with whether it is
    /// a default: its own, then the default a conformed trait declares for
    /// each member it omits, with `Self` as the struct, in an order that
    /// resolves each after the siblings it reads ([`read_order`]).
    pub(super) fn struct_comptime_members(
        &self,
        associated: &[StructComptime],
        conforms: &[String],
    ) -> Vec<(StructComptime, bool)> {
        let mut defaults = Vec::new();
        for trait_name in conforms {
            self.collect_comptime_defaults(trait_name, &mut defaults);
        }
        defaults.retain(|default| associated.iter().all(|member| member.name != default.name));
        let members: Vec<&StructComptime> = associated.iter().chain(&defaults).collect();
        read_order(&members)
            .into_iter()
            .map(|member| {
                let default = defaults.iter().any(|default| default.name == member.name);
                (member.clone(), default)
            })
            .collect()
    }

    /// Registers `comptime` member `member` of struct `owner`, whose scope
    /// is entered, a conformed trait's default when `default` holds, as
    /// upstream emits one member when a use first needs it.
    /// `conformance_conditions` are the struct's conditional conformances: a
    /// member that a conditional trait requires (`Iterable where
    /// conforms_to(T, Copyable)` → `IteratorType`) resolves under that
    /// condition's atoms as well as under its own `where` clause.
    pub(super) fn check_struct_member(
        &mut self,
        owner: &str,
        member: &StructComptime,
        default: bool,
        conformance_conditions: &[(String, GenericConstraint)],
    ) -> Result<(), TypeError> {
        let struct_name = self
            .self_type()
            .filter(|ty| !ty.is_simd())
            .and_then(mojito_types::types::nominal_parts)
            .map_or_else(|| "Self".to_string(), |(name, _)| name.to_string());
        {
            let generator = self
                .partially_bound_generator(&member.params, &member.value)?
                .map(|(params, value)| StructComptime {
                    params,
                    value,
                    ..member.clone()
                });
            let member = generator.as_ref().unwrap_or(member);
            let member_owner = format!("{struct_name}.{}", member.name);
            // A parameterized member's own binders, classified once: its
            // annotation and clause resolve with them open and bound to them,
            // as upstream emits a member's signature in the member's own scope.
            let own_decls = if member.params.is_empty() {
                Vec::new()
            } else {
                self.classify_params(&member_owner, &member.params)?
            };
            // Resolve and classify the annotation now even when the member's
            // symbolic body cannot be checked until application. This keeps
            // associated `comptime NAME: Type where ... = ...` declarations
            // from silently discarding an invalid declared type.
            let member_scope = member_type_scope(&member_owner, &member.params, |slot| {
                self.origin_binder_at(&member.params, slot).is_some()
            });
            self.push_param_scope_as(&own_decls, member_scope.clone())?;
            let requirement = member
                .ty
                .as_ref()
                .map(|annotation| self.ct_member_req_from_anno(&member.params, annotation))
                .transpose();
            self.pop_param_scope();
            let requirement = requirement?;
            // The member's own clause and the conditions of the conditional
            // traits requiring it are assumed while its body resolves; every
            // application re-checks the clause (`availability`), and a
            // conditional conformance is verified to imply the member's clause.
            let compiled =
                self.member_clauses(&own_decls, member_scope.clone(), &member.where_clauses)?;
            let mut facts = Vec::new();
            for constraint in &compiled {
                self.guaranteed_facts(constraint, &mut facts);
            }
            for (trait_name, condition) in conformance_conditions {
                if self.trait_requires_comptime_member(trait_name, &member.name) {
                    self.guaranteed_facts(condition, &mut facts);
                }
            }
            self.push_assumptions(facts);
            // A default is the trait's syntax, typed here only to evaluate
            // this conformer's witness, as upstream evaluates it with `Self`
            // bound and keeps only the attribute.
            let evaluation = default.then(|| self.open_evaluation());
            let resolved = (|| {
                if member.params.is_empty() {
                    // A call is the application of its callee over the
                    // struct's parameters, which each instance evaluates.
                    if let Some(found) = self.raw_origin_read(&member.value) {
                        return Err(match &requirement {
                            Some(CtMemberReq::Value(declared))
                                if !declared.handle().isa::<OriginType>(self.ctx) =>
                            {
                                TypeError::TypeMismatch {
                                    expected: declared.ty().to_string(),
                                    found,
                                    context: format!("comptime member '{}'", member.name),
                                }
                            }
                            _ => raw_origin_value_unsupported(&found),
                        });
                    }
                    // A type requirement converts no value body, as upstream
                    // converts the body's type to the declared metatype.
                    if let Some(mismatch) = member
                        .ty
                        .as_ref()
                        .filter(|_| matches!(requirement, Some(CtMemberReq::Type { .. })))
                        .and_then(|annotation| {
                            self.value_initializer_mismatch(annotation, &member.value)
                        })
                    {
                        return Err(mismatch);
                    }
                    let _lifting = self.lifting_position();
                    let value = self.fold_ct_expr(&member.value)?;
                    let value = match &requirement {
                        Some(CtMemberReq::Value(declared)) => self.declared_member_value(
                            &member.name,
                            &member.value,
                            value,
                            declared.ty(),
                        )?,
                        _ => value,
                    };
                    return Ok::<_, TypeError>((Some(self.associated_member(value)), None));
                }
                // A value annotation declares a value body; without one, or
                // under a metatype, the body is evaluated under its binders,
                // and a type result is the type template, as upstream keeps a
                // result its metatype admits.
                let as_type = (!matches!(&requirement, Some(CtMemberReq::Value(_)))).then(|| {
                    let decls = own_decls.clone();
                    // The whole list is open while the body is lowered, an
                    // origin binder numbered past the struct's, so an
                    // origin's `mut=` reads the member's own binder.
                    let declared = self
                        .classify_param_list_after(
                            &member_owner,
                            &member.params,
                            self.enclosing_type_params.len(),
                        )
                        .map_err(MemberBodyError::Failed)?;
                    self.lower_parameterized_member(
                        &member_owner,
                        &declared,
                        member_scope.clone(),
                        &member.params,
                        &member.value,
                    )
                    .and_then(|template| {
                        let row = |decls| self.table_params(decls).map_err(MemberBodyError::Failed);
                        Ok(MemberTemplate::Type {
                            decls: row(decls)?,
                            declared: row(declared)?,
                            template,
                        })
                    })
                });
                let template = match as_type {
                    Some(Ok(template)) => template,
                    // A declared metatype converts a value body, which no
                    // value converts to.
                    Some(Err(MemberBodyError::NotAType))
                        if let Some(CtMemberReq::Type { bounds, .. }) = &requirement =>
                    {
                        let decls = self.classify_param_list(&member_owner, &member.params)?;
                        return Err(self
                            .parameterized_value_mismatch(&decls, &member.value, bounds)
                            .unwrap_or_else(|| MemberBodyError::NotAType.into_error()));
                    }
                    Some(Err(error)) if matches!(requirement, Some(CtMemberReq::Type { .. })) => {
                        return Err(error.into_error());
                    }
                    attempt => {
                        let declared = match &requirement {
                            Some(CtMemberReq::Value(ty)) => Some(ty.ty()),
                            _ => None,
                        };
                        // A value member is a generator over its whole
                        // declared list, as upstream's is: an application
                        // binds an origin binder in its slot.
                        let decls = self.classify_param_list(&member_owner, &member.params)?;
                        match self.lower_parametric_value(&decls, &member.value, declared) {
                            Ok(body) => MemberTemplate::Value {
                                decls: self.table_params(decls)?,
                                body,
                            },
                            // A body that evaluated neither to a type nor
                            // to a value reports why it did not evaluate.
                            Err(value_error) => {
                                return Err(match attempt {
                                    Some(Err(MemberBodyError::Failed(type_error))) => type_error,
                                    _ => value_error,
                                });
                            }
                        }
                    }
                };
                Ok((None, Some(template)))
            })();
            if let Some(evaluation) = evaluation {
                self.close_evaluation(evaluation);
            }
            self.pop_assumptions();
            match resolved? {
                (Some(value), _) => {
                    // A closed raw list is a plain tuple, so an unannotated
                    // one keeps the list type its body had: a call's result
                    // type, whatever the call folds to, else the folded
                    // list's.
                    let value_type = match &requirement {
                        Some(CtMemberReq::Value(declared)) => Some(declared.clone()),
                        _ => self
                            .member_value_type(&member.value)
                            .or_else(|| {
                                matches!(value.meta(), MetaTy::ParamList(_))
                                    .then(|| self.call_result_type(&member.value))
                                    .flatten()
                            })
                            .map(|ty| self.asked(&ty))
                            .or_else(|| {
                                let open = AstType(InferType::get(self.ctx).into());
                                self.param_expr_ty(&value, open)
                            })
                            .filter(|ty| ty.isa::<ParamListType>(self.ctx))
                            .map(|ty| self.table_type(self.held_type(ty)?))
                            .transpose()?,
                    };
                    // A later member reads an earlier one through `Self`
                    // (`comptime m = Box[Self.n].w`).
                    if let Some(info) = self.structs.get_mut(owner) {
                        if let Some(ty) = value_type {
                            info.associated_value_types.insert(member.name.clone(), ty);
                        }
                        if value.as_type().is_some() {
                            info.associated_spellings
                                .insert(member.name.clone(), member.value.clone());
                        }
                        if !compiled.is_empty() {
                            info.associated_constraints
                                .insert(member.name.clone(), compiled);
                        }
                        info.associated.insert(member.name.clone(), value);
                        info.settle_member(&member.name);
                    }
                }
                (_, Some(template)) => {
                    let param_base = self.enclosing_type_params.len();
                    let definition = ParameterizedMember {
                        binder_owner: member_owner,
                        params: member.params.clone(),
                        template,
                        availability: compiled,
                        param_base,
                    };
                    // A later member reads an earlier one through `Self`
                    // (`comptime both = Self.plus[1] * 10`).
                    if let Some(info) = self.structs.get_mut(owner) {
                        info.parameterized_associated
                            .insert(member.name.clone(), definition);
                        info.settle_member(&member.name);
                    }
                }
                (None, None) => unreachable!("an associated member is a value or a template"),
            }
        }
        Ok(())
    }

    /// The generator an unparameterized `comptime` body over a partially
    /// bound struct names (`comptime Bytes = SIMD[.uint8, _]`, `comptime Q =
    /// B[1, ...]`): its parameters are the struct's own unbound ones, by
    /// their declared names, so `Bytes[16]` and `Bytes[length=16]` bind
    /// them, and the body is the application with each unbound slot reading
    /// its parameter. A `_` slot keeps no default, where a slot a trailing
    /// `...` unbinds keeps its own. `None` when the body binds every slot,
    /// or leaves open an origin or a pack, which keeps its own meaning.
    pub(super) fn partially_bound_generator(
        &self,
        params: &[mojito_ast::ast::TypeParam],
        value: &Expr,
    ) -> Result<Option<(Vec<mojito_ast::ast::TypeParam>, Expr)>, TypeError> {
        let Some((struct_name, args)) = value.bracket_application() else {
            return Ok(None);
        };
        if !params.is_empty() || !args.iter().any(|arg| unbound_slot(arg).is_some()) {
            return Ok(None);
        }
        let Some(info) = self.structs.get(struct_name) else {
            return Ok(None);
        };
        let declared = &info.source_params;
        let explicit: Vec<&mojito_ast::ast::TypeParam> =
            declared.iter().filter(|param| !param.infer_only).collect();
        let mut slots: Vec<Option<ParamArg>> = vec![None; explicit.len()];
        let mut open: Vec<(usize, bool, Expr)> = Vec::new();
        let mut rest = None;
        for (position, arg) in args.iter().enumerate() {
            let (index, inner) = match arg {
                ParamArg::Named { name, value } => {
                    let Some(index) = explicit.iter().position(|param| &param.name == name) else {
                        return Ok(None);
                    };
                    (index, value.as_ref())
                }
                _ if position < explicit.len() => (position, arg),
                ParamArg::Value(_) => return Ok(None),
            };
            match unbound_slot(inner) {
                Some((Unbound::Rest, spelling)) if position + 1 == args.len() => {
                    rest = Some(spelling.clone());
                }
                Some((Unbound::Rest, _)) => return Ok(None),
                Some((Unbound::Hole, spelling)) => open.push((index, false, spelling.clone())),
                None => slots[index] = Some(arg.clone()),
            }
        }
        if let Some(spelling) = rest {
            for (index, slot) in slots.iter().enumerate() {
                if slot.is_none() && open.iter().all(|(open_slot, ..)| *open_slot != index) {
                    open.push((index, true, spelling.clone()));
                }
            }
        }
        open.sort_by_key(|(index, ..)| *index);
        // An open parameter's declaration reads the bound ones as their
        // arguments (`v: Scalar[dt]` over `D[DType.int8, _]`).
        let bound = BoundSiblings(
            explicit
                .iter()
                .zip(&slots)
                .filter_map(|(param, slot)| {
                    let arg = match slot.as_ref()? {
                        ParamArg::Named { value, .. } => value.as_ref(),
                        arg @ ParamArg::Value(_) => arg,
                    };
                    Some((param.name.clone(), arg.clone()))
                })
                .collect(),
        );
        let read = names_spelled(value);
        let mut generator_params = Vec::new();
        for (index, keeps_default, _) in &open {
            let param = explicit[*index];
            let erased = info.explicit_params().nth(*index).is_none_or(|decl| {
                decl.is_origin() || decl.is_origin_mutability_binder(info.params.decls())
            });
            if param.name.starts_with('*') || erased {
                return Ok(None);
            }
            if read.contains(&param.name) {
                return Err(TypeError::Unsupported(format!(
                    "the unbound parameter '{}' of '{struct_name}' shares its name with a \
                     name its bound arguments read",
                    param.name
                )));
            }
            if param
                .spelled_head()
                .into_iter()
                .chain(param.bound_names().map(Into::into))
                .any(|name| bound.0.contains_key(&*name))
            {
                return Err(TypeError::Unsupported(format!(
                    "the unbound parameter '{}' of '{struct_name}' whose bound names a \
                     bound parameter",
                    param.name
                )));
            }
            let mut generator_param = param.clone();
            bound.substitute(&mut generator_param);
            if !keeps_default {
                generator_param.default = None;
            }
            generator_params.push(generator_param);
        }
        // Positional arguments stay a prefix: an unbound positional slot
        // reads its parameter in place, and every other unbound slot binds
        // by keyword.
        let positional = args
            .iter()
            .take_while(|arg| {
                !matches!(arg, ParamArg::Named { .. })
                    && !matches!(unbound_slot(arg), Some((Unbound::Rest, _)))
            })
            .count();
        let mut rewritten = Vec::new();
        for (index, param) in explicit.iter().enumerate() {
            let bound = match &slots[index] {
                Some(ParamArg::Named { value, .. }) => Some(value.as_ref().clone()),
                Some(arg) => Some(arg.clone()),
                None => open
                    .iter()
                    .find(|(slot, ..)| *slot == index)
                    .map(|(.., spelling)| ParamArg::Value(parameter_read(spelling, &param.name))),
            };
            match bound {
                Some(bound) if index < positional => rewritten.push(bound),
                Some(bound) => rewritten.push(ParamArg::Named {
                    name: param.name.clone(),
                    value: Box::new(bound),
                }),
                None => {}
            }
        }
        let Some(applied) = mojito_ast::ast::named_subscript(struct_name, &rewritten, value.span)
        else {
            return Ok(None);
        };
        let mut body = value.clone();
        body.kind = applied.kind;
        Ok(Some((generator_params, body)))
    }

    /// The type of the raw origin `body` reads (`Self.o._mlir_origin`),
    /// upstream's `LITImmOrigin`, `LITMutOrigin`, or `LITOrigin[m]`; `None`
    /// when `body` reads no origin's `_mlir_origin`.
    fn raw_origin_read(&self, body: &Expr) -> Option<String> {
        let base = super::raw_origin_argument(&mojito_ast::ast::ParamArg::Value(body.clone()))?;
        let (_, mutability) = self.resolve_origin_param_arg(&base).ok()?;
        let fixed = match mutability {
            Some(mojito_types::origin::Mutability::Mutable) => Some(true),
            Some(mojito_types::origin::Mutability::Immutable) => Some(false),
            _ => None,
        };
        Some(super::origin_value_type(fixed, true))
    }

    /// The value of a `comptime` member whose body `body` evaluated to
    /// `value`, at its declared value type: a value of another type
    /// converts to the declared one (`comptime f: OptionalReg[Int] =
    /// None`), and one that neither has nor converts to it is rejected, as
    /// at the pin's declaration (`comptime N: Int = True`: "cannot
    /// implicitly convert 'Bool' value to 'Int'").
    fn declared_member_value(
        &self,
        member: &str,
        body: &Expr,
        value: ParamExpr,
        declared: &Ty,
    ) -> Result<ParamExpr, TypeError> {
        if let Some(ty) = value.as_type()
            && let Some(mismatch) = self.type_value_mismatch(self.asked(ty), self.asked(declared))
        {
            return Err(mismatch);
        }
        self.check_raw_list_member(member, &value, declared)?;
        // A symbolic value converts where its instance closes it.
        let symbolic = match value.as_constant() {
            Some(constant) => mojito_types::types::ct_value_is_symbolic(constant),
            None => value.as_type().is_some(),
        };
        if symbolic {
            return Ok(value);
        }
        if let Some(converted) = self.converted_parameter_value(body, &value, declared) {
            return Ok(converted);
        }
        let Some(found) = value.meta().as_value() else {
            return Ok(value);
        };
        // A raw list is `check_raw_list_member`'s; a compile-time string
        // is the `String` it materializes to; a generator converts as a
        // generator argument does, binder names aside, unlike a run-time
        // generator value.
        let (actual, target) = (self.asked(found), self.asked(declared));
        let accepted = actual.isa::<ParamListType>(self.ctx)
            || target.isa::<ParamListType>(self.ctx)
            || self.converts_by_origins(self.asked(found), self.asked(declared))
            || actual.generator_converts(self.ctx, target)
            || target.is_nominal_string(self.ctx)
                && matches!(value.as_constant(), Some(CtValue::Str(_)));
        if !accepted {
            return Err(TypeError::TypeMismatch {
                expected: declared.to_string(),
                found: found.to_string(),
                context: format!("comptime member '{member}'"),
            });
        }
        // A literal at a sized scalar type is that scalar's value
        // (`comptime F: Float64 = 2` is `2.0`); `Int` and `UInt` keep
        // their host form.
        let sized_scalar = !target.is_int(self.ctx) && !target.is_uint(self.ctx);
        let literal = value.as_constant().filter(|constant| {
            matches!(constant, CtValue::IntLiteral(_) | CtValue::FloatLiteral(_))
        });
        Ok(target
            .scalar_simd_dtype(self.ctx)
            .filter(|_| sized_scalar)
            .zip(literal)
            .and_then(|(dtype, literal)| {
                self.param_context
                    .constant(CtValue::Simd {
                        dtype,
                        lanes: vec![mojito_types::ct::CtLane::from_value(literal, dtype)?],
                    })
                    .ok()
            })
            .unwrap_or(value))
    }

    /// The form a struct's associated member holds of its folded body
    /// `value`: a type as itself, a closed value as its constant with the
    /// declared type a value argument keeps
    /// ([`ParamContext::typed_value_argument`]), and a residual as it is.
    fn associated_member(&self, value: ParamExpr) -> ParamExpr {
        if value.as_type().is_some() {
            return value;
        }
        match value.as_constant() {
            Some(constant) => self
                .param_context
                .typed_value_argument(constant.clone(), value.meta().clone()),
            None => value,
        }
    }

    /// A raw-list member's body converts to its declared list
    /// (`comptime _types: KGENParamListType[Copyable] = Self.Ts.values`
    /// over `*Ts: AnyType` does not), as at the pin's declaration.
    fn check_raw_list_member(
        &self,
        member: &str,
        value: &ParamExpr,
        declared: &Ty,
    ) -> Result<(), TypeError> {
        let declared = self.asked(declared);
        let Some(actual) = self
            .param_expr_ty(value, declared)
            .filter(|actual| actual.isa::<ParamListType>(self.ctx))
        else {
            return Ok(());
        };
        if !declared.isa::<ParamListType>(self.ctx) || self.param_list_converts(actual, declared) {
            return Ok(());
        }
        Err(TypeError::ParamListConversion {
            param: member.to_string(),
            from: actual.display(self.printer()).to_string(),
            to: declared.display(self.printer()).to_string(),
        })
    }

    /// A trait requirement's default converts to its declared value type
    /// at the trait, as the pin checks it there (`comptime K: Int = "x"`
    /// is rejected before any conformer takes it). A default that reads
    /// `Self` does not evaluate here and is checked at each conformer that
    /// takes it ([`Self::check_struct_member`]).
    pub(super) fn check_requirement_default(
        &self,
        member: &str,
        default: &Expr,
        declared: &Ty,
    ) -> Result<(), TypeError> {
        let _lifting = self.lifting_position();
        let Ok(value) = self.fold_ct_expr(default) else {
            return Ok(());
        };
        self.declared_member_value(member, default, value, declared)
            .map(drop)
    }

    /// The defaulted `comptime` requirements `trait_name` and its parents
    /// declare, parents first, a refinement's default replacing its
    /// parent's.
    pub(super) fn collect_comptime_defaults(
        &self,
        trait_name: &str,
        out: &mut Vec<StructComptime>,
    ) {
        let Some(info) = self.traits.get(trait_name) else {
            return;
        };
        for parent in &info.refines {
            self.collect_comptime_defaults(parent, out);
        }
        for default in &info.comptime_defaults {
            match out.iter_mut().find(|member| member.name == default.name) {
                Some(slot) => slot.clone_from(default),
                None => out.push(default.clone()),
            }
        }
    }

    /// Whether `trait_name` (or a trait it refines) declares the comptime
    /// member `member` — the member a conditional conformance to it requires.
    fn trait_requires_comptime_member(&self, trait_name: &str, member: &str) -> bool {
        let Some(info) = self.traits.get(trait_name) else {
            return false;
        };
        info.comptime_members.contains_key(member)
            || info
                .refines
                .iter()
                .any(|parent| self.trait_requires_comptime_member(parent, member))
    }

    /// Lower the body of a parameterized associated type — or a generic
    /// top-level comptime alias — to its symbolic type template, or answer
    /// that it evaluates to a value ([`MemberBodyError::NotAType`]). The
    /// declaration's own parameters are put in scope (any enclosing struct's
    /// parameters already are), so type parameters resolve to their binders, value
    /// parameters to a residual parameter expression, and origin parameters to `Origin::Param`;
    /// concrete resolution substitutes an application's arguments into the result.
    /// A bracket whose head names no type (`__mlir_attr[...]`) is evaluated
    /// like any other body, so a type result is a type template whatever
    /// head spells it.
    pub(super) fn lower_parameterized_member(
        &mut self,
        owner: &str,
        decls: &[ParamDecl],
        scope: HashMap<String, Ty>,
        params: &[mojito_ast::ast::TypeParam],
        body: &Expr,
    ) -> Result<TableType, MemberBodyError> {
        // Member type parameters resolve as their binders (via the `tparams` scope
        // the caller built, like a generic def's parameters); origin parameters
        // resolve to `Origin::Param` via `enclosing_type_params`; value
        // parameters resolve to a residual parameter expression through the value
        // scope `decls` open.
        let saved = self.enclosing_type_params.len();
        let saved_decls = self.enclosing_param_decls.len();
        // A list that fails to classify was rejected where it is declared.
        let classified = self
            .classify_param_list_after(owner, params, saved)
            .unwrap_or_default();
        self.push_param_scope_as(decls, scope)
            .map_err(MemberBodyError::Failed)?;
        self.enclosing_type_params.extend(params.iter().cloned());
        self.enclosing_param_decls.extend(classified);
        // The body's own occurrence records what it resolved to, under the
        // member's parameters.
        let template = match &body.kind {
            // A bracket whose head names no type (`__mlir_attr[...]`) is
            // evaluated like any other body, as `named_type` falls back to
            // `value_headed_type`.
            _ if let Some((name, args)) = self.parameter_application(body) => {
                match self.applied_type(name, &args) {
                    Err(TypeError::UnknownType(unknown)) if unknown == name => {
                        self.body_template(body)
                    }
                    applied => applied
                        .and_then(|(template, attributes)| {
                            self.record_declared_attributes(body.source_span(), &attributes);
                            self.table_type(template)
                        })
                        .map_err(MemberBodyError::Failed),
                }
            }
            // A function type with its own binders (`def[dtype: DType,
            // width: SIMDLength, //](SIMD[dtype, width]) thin -> …`) is the
            // parametric function type a callable bound's is.
            ExprKind::FunctionType(callable) if !callable.type_params.is_empty() => self
                .lower_anonymous_callable_type(&format!("$callable:{owner}"), callable, params)
                .and_then(|template| self.table_type(template))
                .map_err(MemberBodyError::Failed),
            _ => self.body_template(body),
        };
        if let Ok(template) = &template
            && body.is_type_expression()
        {
            self.record_at(body.source_span()).type_operand = Some(template.handle());
        }
        self.enclosing_type_params.truncate(saved);
        self.enclosing_param_decls.truncate(saved_decls);
        self.pop_param_scope();
        template
    }

    /// Lower the value body of a parameterized `comptime` member or generic
    /// alias to its symbolic template: upstream's generator over the
    /// declaration's own binders, which every application binds by
    /// substitution. A declared type converts the body as an alias
    /// initializer is converted.
    pub(super) fn lower_parametric_value(
        &self,
        decls: &[ParamDecl],
        body: &Expr,
        declared: Option<&Ty>,
    ) -> Result<ParamExpr, TypeError> {
        self.push_param_scope(decls)?;
        let compiled = {
            let _lifting = self.lifting_position();
            self.compile_dependent_ct_expr(body).map(|compiled| {
                let converted =
                    declared.and_then(|ty| self.converted_parameter_value(body, &compiled, ty));
                (compiled, converted)
            })
        };
        self.pop_param_scope();
        let (compiled, converted) = compiled?;
        let Some(ty) = declared else {
            return Ok(compiled);
        };
        if let Some(converted) = converted {
            return Ok(converted);
        }
        let mismatch = |found: String| TypeError::TypeMismatch {
            expected: ty.to_string(),
            found,
            context: "a compile-time value declared with a type".to_string(),
        };
        if let Some(value) = compiled.as_constant() {
            return self
                .param_context
                .constant_as(value.clone(), ty)
                .map_err(|_| mismatch(value.to_string()));
        }
        // A type body converts through its metatype, which converts to no
        // value type.
        if let ParamKind::TypeShape(shape) = compiled.kind()
            && let Some(mismatch) = self.type_value_mismatch(self.asked(shape), self.asked(ty))
        {
            return Err(mismatch);
        }
        match compiled.meta().as_value() {
            Some(actual) if self.converts_by_origins(self.asked(actual), self.asked(ty)) => {
                Ok(compiled)
            }
            Some(actual) => Err(mismatch(actual.to_string())),
            None => Err(mismatch(compiled.meta().to_string())),
        }
    }

    /// Apply a parametric value template: `args` bound to `decls` through
    /// the contract a struct application uses (arity, bounds, defaults,
    /// `where` clauses), substituted into `body` beside the `outer`
    /// bindings, and folded. A list leaving slots unbound (`Add[10, _]`)
    /// is the template's generator bound partially, upstream's
    /// `#kgen.bind_params`. Returns the bound arguments beside the value,
    /// `None` at an unbound slot.
    pub(super) fn apply_parametric_value(
        &self,
        label: &str,
        decls: &[ParamDecl],
        body: &ParamExpr,
        args: &[mojito_ast::ast::ParamArg],
        mut bindings: mojito_types::param_expr::ParamBindings,
    ) -> Result<(ParamExpr, Vec<Option<TyArg>>), TypeError> {
        let (arguments, unbound) = self.resolve_partial_use_params(label, decls, args)?;
        let context = &self.param_context;
        if let Some(closed) = arguments.iter().cloned().collect::<Option<Vec<_>>>() {
            self.bind_declared(&mut bindings, decls, &closed)?;
            // An origin binder binds in the value's type too, so an
            // `Origin`-valued body names its argument's origin.
            let value = context
                .replace(body, &bindings)
                .and_then(|replaced| context.fold(&replaced))
                .map_err(param_error)?;
            let value =
                context.bind_value_origins(value, &declared_origin_bindings(decls, &closed));
            return Ok((value, arguments));
        }
        let body = context.replace(body, &bindings).map_err(param_error)?;
        let generator = self.generator_constant(unbound_generator_params(decls, &unbound), body)?;
        let value = self.bind_generator(&generator, &arguments)?;
        Ok((value, arguments))
    }

    /// The parametric value `expr` applies, when it is one: a value-bodied
    /// generic alias (`twice[k]`, `Twice[3]`, `plus_one[n=3]`) or a
    /// struct's parameterized member, value- or type-bodied
    /// (`S[10].plus[2]`, `Self.get[1]`, `Self.Get[0]`), bound at the
    /// application. `None` for any other expression.
    pub(super) fn parametric_value_application(
        &self,
        expr: &Expr,
    ) -> Option<Result<ParamExpr, TypeError>> {
        let (object, args) = match &expr.kind {
            ExprKind::Index { object, index } => (object, subscript_param_args(index)),
            ExprKind::MultiIndex { object, args } => (object, multi_subscript_param_args(args)?),
            _ => return None,
        };
        match &object.kind {
            ExprKind::Identifier(name) => self
                .value_alias_application(name, &args)
                .or_else(|| self.generator_application_of(object, &args)),
            ExprKind::Member {
                object: base,
                field,
            } => self
                .parameterized_member_application(base, field, &args)
                .or_else(|| self.generator_application_of(object, &args)),
            _ => None,
        }
    }

    /// The application of a generator value `object` names to `args`
    /// (`g[4]` over `comptime g = T.get`, `G[3]` over a parameter `G:
    /// __generator_type[Idx: Int] Int`, `f[4]` over a generic callable
    /// parameter `f: def[n: Int]() thin -> Int`), upstream's
    /// `#kgen.bind_params`:
    /// the bracket list is bound against the generator type's parameters
    /// as an alias application's is. `None` when `object` denotes no
    /// generator.
    pub(super) fn generator_application_of(
        &self,
        object: &Expr,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Option<Result<ParamExpr, TypeError>> {
        let generator = match &object.kind {
            ExprKind::Identifier(name) => self.value_parameter_in_scope(name).or_else(|| {
                matches!(self.module_values.get(name), Some(CtValue::Generator(_)))
                    .then(|| self.compile_dependent_ct_expr(object).ok())
                    .flatten()
            })?,
            ExprKind::Member { object, field } => self.type_member_value(object, field)?.ok()?,
            _ => return None,
        };
        let params = generator.meta().as_value()?.generator_params()?.to_vec();
        let label = generator.to_string();
        Some((|| {
            let (arguments, unbound) = self.resolve_partial_use_params(&label, &params, args)?;
            let generator = match generator.as_constant() {
                Some(CtValue::Generator(value)) if unbound.any_open() => self.generator_constant(
                    unbound_generator_params(&value.params, &unbound),
                    value.body.clone(),
                )?,
                _ => generator,
            };
            self.bind_generator(&generator, &arguments)
        })())
    }

    /// The application of the value-bodied generic alias `name` to `args`,
    /// or of a type-bodied one leaving slots unbound (`Second[Int, _]`), the
    /// type generator over them. `None` when `name` names a binding, a value
    /// binder, or no such alias.
    pub(super) fn value_alias_application(
        &self,
        name: &str,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Option<Result<ParamExpr, TypeError>> {
        if self.binds(name) || self.value_parameter_in_scope(name).is_some() {
            return None;
        }
        let alias = self.comptime_aliases.get(name)?;
        let body = match &alias.body {
            AliasBody::Value(body) => body.clone(),
            AliasBody::OriginValue => {
                return Some(self.origin_value_application(name, args).and_then(
                    |(origin, mutable)| {
                        let construction = super::origins::origin_construction(
                            &origin,
                            mutable,
                            args.iter().find_map(|argument| match argument {
                                mojito_ast::ast::ParamArg::Named { value, .. } => match &**value {
                                    mojito_ast::ast::ParamArg::Value(expr) => Some(expr),
                                    mojito_ast::ast::ParamArg::Named { .. } => None,
                                },
                                mojito_ast::ast::ParamArg::Value(expr) => Some(expr),
                            }),
                        )?;
                        self.evaluating(|| {
                            self.infer(&construction)?;
                            self.called_application(&construction).ok_or_else(|| {
                                TypeError::NotComptime(format!(
                                    "the origin value '{name}' before 'Origin' is declared"
                                ))
                            })
                        })
                    },
                ));
            }
            AliasBody::Type(ty)
                if mojito_ast::call::bracket_unbound_slots(alias.params.decls(), args)
                    .is_ok_and(|unbound| unbound.any_open()) =>
            {
                self.param_context.type_shape(ty.ty().clone())
            }
            _ => return None,
        };
        Some(
            self.apply_parametric_value(
                name,
                alias.params.decls(),
                &body,
                args,
                mojito_types::param_expr::ParamBindings::new(),
            )
            .map(|(value, _)| value),
        )
    }

    /// The generic alias `name` read unapplied (`Twice`, `Id`): the
    /// generator its declaration is, upstream's `#kgen.gen`, over a value,
    /// a predicate, or a type body. `None` when
    /// `name` names a binding or no such alias.
    pub(super) fn alias_generator(&self, name: &str) -> Option<ParamExpr> {
        if self.binds(name) {
            return None;
        }
        let alias = self.comptime_aliases.get(name)?;
        if alias.params.decls().is_empty() {
            return None;
        }
        let body = match &alias.body {
            AliasBody::Value(body) => body.clone(),
            AliasBody::Predicate(_) => alias.predicate_value.clone()?,
            AliasBody::Type(ty) => self.param_context.type_shape(ty.ty().clone()),
            AliasBody::Generator | AliasBody::OriginValue => return None,
        };
        self.generator_constant(alias.params.decls().to_vec(), body)
            .ok()
    }

    /// Whether `expr` applies a value-bodied generic alias (`First[5, 6]`).
    pub(super) fn applies_value_alias(&self, expr: &Expr) -> bool {
        let Some((name, _)) = expr.bracket_application() else {
            return false;
        };
        !self.binds(name)
            && self.comptime_aliases.get(name).is_some_and(|alias| {
                matches!(alias.body, AliasBody::Value(_) | AliasBody::OriginValue)
            })
    }

    /// The parameterized member `field` of the struct `object` names, its
    /// generator applied to `args` at the struct's arguments, upstream's
    /// `#kgen.bind_params` whether the body is a value (`S[10].plus[2]`,
    /// `Self.get[1]`) or a type (`Self.Get[0]`, `W[Int].Get[0]`). A value
    /// member's own `where` clauses are checked against both; a type
    /// member binds as its annotation read does. Through a type parameter
    /// (`T.get[0]`) it is the bound's generator requirement applied, which
    /// the elaborator answers per instance, and through a trait's own
    /// `Self` the trait's requirement, which a conformer's substitution
    /// answers. `None` when `object` names no
    /// type or `field` is no parameterized member of it.
    pub(super) fn parameterized_member_application(
        &self,
        object: &Expr,
        field: &str,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Option<Result<ParamExpr, TypeError>> {
        let subject = self.member_subject(object)?;
        let asked = self.asked(&subject);
        if asked.type_binder(self.ctx).is_some() {
            let (params, result) =
                self.lookup_trait_generator(&self.refined_bound(asked)?, field)?;
            return Some(self.generator_application(&subject, field, params, &result, args));
        }
        if asked.is_self_type(self.ctx) {
            let CtMemberReq::Value(ty) = self.trait_self_comptime.last()?.get(field)? else {
                return None;
            };
            let generator = ty.ty().as_generator()?;
            return Some(self.generator_application(
                &subject,
                field,
                &generator.params,
                &generator.yielded(),
                args,
            ));
        }
        // A pointer's members are the declared `Pointer`'s.
        let (name, arguments) = if asked.is_pointer(self.ctx) {
            let applied = self.member_struct(asked, field)?;
            (
                SymbolRef::new(applied.symbol.as_str()),
                self.held_arguments(&applied.args).ok()?,
            )
        } else {
            self.struct_application(asked)?
        };
        let info = self.structs.get(&name)?;
        let member = info.parameterized_associated.get(field)?;
        let MemberTemplate::Value { decls, body } = &member.template else {
            return Some(
                self.member_application(&subject, field, args)
                    .map(|ty| self.param_context.type_shape(ty)),
            );
        };
        let decls = decls.decls();
        let label = format!("{subject}.{field}");
        Some((|| {
            let mut outer = mojito_types::param_expr::ParamBindings::new();
            self.bind_declared(&mut outer, info.params.decls(), &arguments)?;
            let (value, bound) = self.apply_parametric_value(&label, decls, body, args, outer)?;
            let value = self
                .param_context
                .bind_value_origins(value, &struct_origin_bindings(info, &arguments));
            // A partial binding's `where` clauses wait for its application.
            if let Some(bound) = bound.into_iter().collect::<Option<Vec<_>>>() {
                self.validate_member_availability(
                    &label,
                    &member.availability,
                    &info.decls(),
                    &info.view_arguments(&arguments),
                    decls,
                    decls.iter().map(ParamDecl::name).zip(&bound),
                )?;
            }
            self.reject_generator_dependence(object, field, &value)?;
            Ok(value)
        })())
    }

    /// A bound's generator requirement `field` (`comptime get[idx: Int]:
    /// Int`) applied through the type parameter `subject` to `args`: bound
    /// against the requirement's own parameters (arity, keywords by its
    /// names, kinds, `where` clauses), the read the elaborator answers from
    /// the instance's member.
    fn generator_application(
        &self,
        subject: &Ty,
        field: &str,
        params: &[ParamDecl],
        result: &Ty,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<ParamExpr, TypeError> {
        let label = format!("{subject}.{field}");
        let (arguments, _) = self.resolve_partial_use_params(&label, params, args)?;
        let context = &self.param_context;
        let unapplied = context.type_member(
            &context.type_shape(subject.clone()),
            field,
            &[],
            mojito_types::param_expr::MetaTy::value(Ty::generator(params.to_vec(), result.clone())),
        );
        self.bind_generator(&unapplied, &arguments)
    }

    /// The constant generator over `params` whose body is `body`,
    /// upstream's `#kgen.gen`.
    fn generator_constant(
        &self,
        params: Vec<ParamDecl>,
        body: ParamExpr,
    ) -> Result<ParamExpr, TypeError> {
        self.param_context
            .constant(CtValue::Generator(Box::new(
                mojito_types::ct::GeneratorValue { params, body },
            )))
            .map_err(param_error)
    }

    /// `generator` bound to bracket `arguments`, `None` leaving a slot
    /// unbound: upstream's `#kgen.bind_params`.
    fn bind_generator(
        &self,
        generator: &ParamExpr,
        arguments: &[Option<TyArg>],
    ) -> Result<ParamExpr, TypeError> {
        let context = &self.param_context;
        let params = generator
            .meta()
            .as_value()
            .and_then(|ty| ty.generator_params().map(<[ParamDecl]>::to_vec))
            .unwrap_or_default();
        let arguments = arguments
            .iter()
            .enumerate()
            .map(|(index, argument)| {
                argument
                    .as_ref()
                    .map(|argument| match params.get(index) {
                        Some(decl) => context.argument_expr(decl, argument),
                        None => Err(mojito_types::param_expr::ParamError::TypeMismatch {
                            operation: "parameter binding".to_string(),
                            expected: format!("{} argument(s)", params.len()),
                            found: arguments.len().to_string(),
                        }),
                    })
                    .transpose()
                    .map_err(param_error)
            })
            .collect::<Result<Vec<_>, _>>()?;
        context
            .bind_params(generator, &arguments)
            .map_err(param_error)
    }

    /// Check a parameterized member's own `where` clauses at an
    /// application: the struct's arguments bound to its declarations, and
    /// the member's to the member's own (`member_decls`), which its clauses
    /// are bound to. A clause over arguments still symbolic is checked per
    /// instance.
    pub(super) fn validate_member_availability<'a>(
        &self,
        label: &str,
        availability: &[GenericConstraint],
        struct_decls: &[ParamDecl],
        struct_arguments: &'a [TyArg],
        member_decls: &[ParamDecl],
        member_arguments: impl IntoIterator<Item = (&'a str, &'a TyArg)>,
    ) -> Result<(), TypeError> {
        if availability.is_empty() {
            return Ok(());
        }
        let mut environment = ConstraintEnvironment::declared(struct_decls, struct_arguments);
        for (name, argument) in member_arguments {
            environment.bind_named(&[member_decls], name, argument);
        }
        if environment.arguments().any(tyarg_is_symbolic) {
            return Ok(());
        }
        availability.iter().try_for_each(|constraint| {
            self.validate_constraint_in_environment(label, constraint, &environment)
        })
    }

    /// Evaluate a compile-time expression to the attribute a struct member, a
    /// bracket argument, or a constant holds: its parameter expression
    /// ([`Self::compile_dependent_ct_expr`]), folded, as upstream's sema hands
    /// out the attribute itself. A closed value is its constant
    /// ([`ParamExpr::as_constant`]). Member reads, parametric applications,
    /// and type applications record what they denote at their spans, for the
    /// emitter to carry where a bracket argument is read as a value.
    pub(super) fn fold_ct_expr(&self, expr: &Expr) -> Result<ParamExpr, TypeError> {
        self.fold_ct(expr, Recording::Record)
    }

    /// Compile a compile-time expression into its typed parameter
    /// expression, as upstream's parameter emitter does: one name lookup,
    /// with operator semantics and canonical form from [`ParamContext`].
    pub(super) fn compile_dependent_ct_expr(&self, expr: &Expr) -> Result<ParamExpr, TypeError> {
        self.build_ct(expr, Recording::Silent)
    }

    /// The type `expr` denotes in a compile-time position, read by the one
    /// builder: `None` when it builds to a value. A type records what it
    /// denotes at its span (a type operand's fact, its bracket attributes).
    pub(super) fn type_operand_expression(&self, expr: &Expr) -> Result<Option<Ty>, TypeError> {
        if !self
            .evaluating(|| self.build_ct(expr, Recording::Silent))?
            .meta()
            .is_type()
        {
            return Ok(None);
        }
        self.build_ct(expr, Recording::Record)
            .map(|built| Some(mojito_types::types::DependentType::resolve(built)))
    }

    /// The type `expr` denotes where only a type is accepted (an annotation,
    /// a type parameter's bracket argument), built by the one builder, as
    /// upstream's `emitExprType` emits the expression and `emitType` rejects
    /// a value ("expected a type, not a value"). Builds silently: the caller
    /// records once the type is accepted.
    pub(super) fn denoted_type(&self, expr: &Expr, context: &str) -> Result<TableType, TypeError> {
        self.denotation(expr)?.ok_or_else(|| not_a_type(context))
    }

    /// [`Self::denoted_type`] with the type's own type as built: a type
    /// selected from a list typed `KGENParamList[Trait]` is a value of that
    /// trait ([`MetaTy::Trait`]), which [`DependentType::resolve`] forgets
    /// once the selection folds; any other type is a plain [`MetaTy::Type`].
    pub(super) fn denoted_typed_type(
        &self,
        expr: &Expr,
        context: &str,
    ) -> Result<(TableType, MetaTy), TypeError> {
        self.typed_denotation(expr)?
            .ok_or_else(|| not_a_type(context))
    }

    /// The type an annotation expression `expr` denotes
    /// ([`Self::denoted_type`]), its build failure read as
    /// [`Self::annotation_failure`] reads it. Any other expression the
    /// compile-time builder cannot read is emitted as an ordinary
    /// expression, as upstream's `emitExprType` emits it before folding
    /// it: one that fails reports why (`Int & Copyable` is an invalid
    /// `__and__` call, `M.f()` over an undeclared `M` an unknown
    /// declaration), and one that types is a value, which `emitType`
    /// rejects (`P(1)`, `TypeList[Ts.values]()`).
    pub(super) fn annotation_type(&self, expr: &Expr) -> Result<TableType, TypeError> {
        const CONTEXT: &str = "type annotation";
        self.denotation(expr)
            .map_err(|error| match self.annotation_failure(expr, error) {
                AnnotationFailure::Reported(error) => error,
                AnnotationFailure::Unread(_) => self
                    .infer_as_expression(expr)
                    .map_or_else(|error| error, |_| not_a_type(CONTEXT)),
            })?
            .ok_or_else(|| not_a_type(CONTEXT))
    }

    /// Whether `name` is a declaration in scope: a variable, a `comptime`
    /// value, a function, a trait, or any name the compile-time builder
    /// reads (a type, an alias, a parameter).
    pub(super) fn declares(&self, name: &str) -> bool {
        self.binds(name)
            || self.local_comptime_value(name).is_some()
            || self.overload_sets.is_function(name)
            || self.traits.contains_key(name)
            || mojito_types::conformance::COMPILER_TRAITS.contains(&name)
            || !matches!(
                self.build_ct_name(name, Recording::Silent),
                Err(TypeError::NotComptime(unknown)) if unknown == name
            )
    }

    /// Whether `expr` evaluates to a type, upstream's `emitExprType`
    /// question: a type-shaped expression whose compile-time value has the
    /// type metatype (`Int`, `pair[1, 2]`, `G[3]`), not a value constant
    /// (`XS[1]`) or a trait. The build is an evaluation: only its answer is
    /// kept.
    pub(super) fn denotes_type_value(&self, expr: &Expr) -> bool {
        self.may_denote_type(expr)
            && self.evaluating(|| {
                self.build_ct(expr, Recording::Silent)
                    .is_ok_and(|built| built.meta().is_type())
            })
    }

    /// The pin's verdict on a type application that leaves a parameter it
    /// cannot infer open (`Pointer[Int]`, whose `origin` has no default),
    /// evaluated as [`Self::denotes_type_value`]'s question is.
    pub(super) fn uninferred_type_application(&self, expr: &Expr) -> Option<TypeError> {
        if !self.may_denote_type(expr) {
            return None;
        }
        self.evaluating(|| self.build_ct(expr, Recording::Silent).err())
            .filter(|error| matches!(error, TypeError::CannotInferParam { .. }))
    }

    /// `type_of(operand)`, upstream's `MagicFunctionNode::emitTypeOf`: the
    /// type of the operand, which is typed without being evaluated (inside a
    /// probe, as upstream emits it into a block it then erases). A trait or a
    /// trait composition gives the trait metatype. A literal's type carries
    /// its value (`IntLiteral[4]`, `StringLiteral["ab"]`). A type operand's
    /// metatype has no `Ty` upstream, so it is rejected. In a signature the operand reads the parameters
    /// declared before it ([`Self::in_signature_scope`]).
    pub(super) fn type_of_operand(&self, operand: &Expr) -> Result<Ty, TypeError> {
        if let Some(value) = self.trait_value(operand) {
            return self.held_type(AstType::trait_metatype(self.ctx, value?.ty));
        }
        if self.denotes_type_value(operand) {
            return Err(TypeError::Unsupported(
                "'type_of' of a type is not supported yet".to_string(),
            ));
        }
        // A signature declares no value binder as a variable, so its
        // binder's type is read off the parameter.
        if let ExprKind::Identifier(name) = &operand.kind
            && !self.binds(name)
            && let Some(ty) = self
                .value_parameter_in_scope(name)
                .and_then(|value| value.meta().value_ty())
        {
            return Ok(ty);
        }
        // A literal's type carries its value: `type_of("ab")` is
        // `StringLiteral["ab"]`, `type_of(N + 2.5)` over `comptime N = 4`
        // `FloatLiteral[6.5]`, and `type_of(M)` over `comptime M: Int = 4`
        // the `Int` it materialized as.
        self.held_type(self.infer_as_expression(operand)?)
    }

    /// `expr` typed as an ordinary expression without being evaluated,
    /// inside a probe and outside any annotation, as upstream emits an
    /// operand into a block it then erases.
    pub(super) fn infer_as_expression(&self, expr: &Expr) -> Result<AstType, TypeError> {
        let depth = self.annotation_depth.replace(0);
        let typed = self.probe(|| self.infer(expr));
        self.annotation_depth.set(depth);
        typed
    }

    /// A type comparison read as a value (`print(T == Int)`, `comptime b = T
    /// == Int`, `show[T == Int]()`): one compile-time `Bool` parameter value
    /// over type-valued operands, recorded at its span for the emitter to
    /// read, as upstream's comparison of two types is. `None` when `expr`
    /// compares no type.
    pub(super) fn infer_type_comparison(&self, expr: &Expr) -> Result<Option<AstType>, TypeError> {
        let ExprKind::Infix(
            op
            @ (InfixOp::Eq | InfixOp::Ne | InfixOp::Lt | InfixOp::Le | InfixOp::Gt | InfixOp::Ge),
            left,
            right,
        ) = &expr.kind
        else {
            return Ok(None);
        };
        if !self.denotes_type_value(left) && !self.denotes_type_value(right) {
            return Ok(None);
        }
        self.reject_type_parameter_comparison(*op, left, right)?;
        let value = self.build_ct(expr, Recording::Record)?;
        self.record_member_value(expr.source_span(), value);
        Ok(Some(AstType::bool(self.ctx)))
    }

    /// The member `field` the enclosing struct's shell holds, as resolved
    /// so far: `SIMD`'s too, whose `Self` is the bridged vector.
    fn self_struct_member(&self, field: &str) -> Option<&ParamExpr> {
        let (name, _) = mojito_types::types::nominal_parts(self.self_type()?)?;
        self.structs.get(name)?.associated.get(field)
    }

    /// An `enum`'s case without a payload (`comptime eof: Self =
    /// Self.__enum_init(__EnumStorage[...](None, index=0))`): the frozen enum
    /// whose storage holds that case, as upstream's parameter domain holds
    /// the value `__enum_init` builds. `None` for any other expression.
    fn frozen_enum_case(&self, expr: &Expr) -> Option<Result<CtValue, TypeError>> {
        let ExprKind::MethodCall {
            object,
            method,
            args,
            kwargs,
        } = &expr.kind
        else {
            return None;
        };
        let [storage] = args.as_slice() else {
            return None;
        };
        let ExprKind::Call {
            name,
            param_args,
            args: payload,
            kwargs: index,
        } = &storage.kind
        else {
            return None;
        };
        let [
            mojito_ast::ast::KwArg {
                name: index_name,
                value:
                    Expr {
                        kind: ExprKind::Int(index),
                        ..
                    },
            },
        ] = index.as_slice()
        else {
            return None;
        };
        let (enum_name, enum_arguments) = self
            .self_ty
            .as_ref()
            .and_then(|ty| self.struct_application(ty.handle()))?;
        let index = index
            .to_u64()
            .and_then(|index| usize::try_from(index).ok())?;
        (self.enum_declaration
            && method == "__enum_init"
            && matches!(&object.kind, ExprKind::Identifier(name) if name == "Self")
            && kwargs.is_empty()
            && name == mojito_types::types::ENUM_STORAGE_TYPE_NAME
            && matches!(
                payload.as_slice(),
                [Expr {
                    kind: ExprKind::None,
                    ..
                }]
            )
            && index_name == "index"
            && enum_arguments.is_empty())
        .then(|| {
            let (storage, _) = self.enum_storage_type(param_args)?;
            let alternatives = self
                .asked(&storage)
                .dyn_cast::<VariantType>(self.ctx)
                .map(|storage| storage.0.clone())
                .ok_or_else(|| {
                    TypeError::InvariantViolation("an enum's storage is not a variant".to_string())
                })?
                .into_iter()
                .map(|alternative| self.held_type(alternative))
                .collect::<Result<_, _>>()?;
            Ok(CtValue::Struct {
                name: enum_name,
                fields: vec![(
                    "__enum_storage".to_string(),
                    CtValue::Variant {
                        alternatives,
                        index,
                        payload: None,
                    },
                )],
            })
        })
    }

    /// Whether `name` is a vector-type alias naming a closed `SIMD`
    /// instance (`U256`, `Int32`), whose construction is `SIMD`'s.
    fn names_vector_alias(&self, name: &str) -> bool {
        name != LangItem::Simd.linked()
            && matches!(
                self.ty_value_from_name(name, &[]),
                Ok(Some(CtValue::Type(ty))) if ty.known_simd().is_some()
            )
    }

    /// The scalar conversion `expr`, `name(operand)` to the scalar
    /// `target`: an operand already of `target`, a closed value's
    /// materialization at it, a `SIMDLength`'s lane count for `Int`, or else
    /// the application of the initializer the conversion resolves, as the
    /// pin applies `Int.__init__` to `half(n)` or `UInt(3)`.
    fn scalar_conversion(
        &self,
        expr: &Expr,
        name: &str,
        target: &Ty,
        operand: &ParamExpr,
    ) -> Result<ParamExpr, TypeError> {
        // `Int(m)` of a `SIMDLength` is its lane count: upstream's builtin
        // `SIMD.__init__(SIMDLength)` folded.
        if self.is_simd_length_value(operand) && self.asked(target).is_int(self.ctx) {
            return mojito_types::types::simd_length_image(&self.param_context, operand)
                .map_err(param_error);
        }
        match operand.as_constant() {
            None => (*operand.meta() == MetaTy::value(target.clone()))
                .then(|| operand.clone())
                .or_else(|| self.called_application(expr))
                .ok_or_else(|| {
                    TypeError::NotComptime(format!(
                        "'{name}' conversion of a symbolic '{}' value",
                        operand.meta()
                    ))
                }),
            Some(value) => {
                let rendered = value.to_string();
                match value.clone().materialize_as(target) {
                    Some(converted) => self.ct_param(converted),
                    None => self.called_application(expr).ok_or_else(|| {
                        TypeError::NotComptime(format!(
                            "'{name}({rendered})' is not a compile-time {name}"
                        ))
                    }),
                }
            }
        }
    }

    /// The declared type of the function-local `comptime` binding of a raw
    /// parameter list `name` names (its initializer's type, or its
    /// annotation's), as upstream types an alias by its attribute. `None`
    /// where the innermost binding of `name` is no raw list's.
    pub(super) fn local_comptime_list_type(&self, name: &str) -> Option<AstType> {
        let depth = self
            .local_comptime_parameters
            .iter()
            .rposition(|scope| scope.contains_key(name))?;
        self.local_comptime_list_types
            .get(depth)?
            .get(name)
            .map(TableType::handle)
    }

    /// The application a local `comptime NAME = f(…)` binding denotes, or a
    /// field chain of one (`comptime s = H(mk(3)).c`), which each of its
    /// reads materializes as upstream's alias reference does: the binding
    /// has no storage of its own, and a field is upstream's `load_from_mem`
    /// of the evaluated application, running no copy or move initializer.
    /// `None` for any other binding, and for a name an inner binding
    /// shadows.
    pub(super) fn local_comptime_application(&self, name: &str) -> Option<ParamExpr> {
        let scope = self.binding_scope(name)?;
        if scope == 0 || self.function_bases.is_empty() {
            return None;
        }
        self.local_comptime_parameters
            .get(scope)?
            .get(name)
            .map(|(_, expression)| expression)
            .filter(|expression| applies_through_fields(expression))
            .cloned()
    }

    /// The reference a read of the value binder `name` is, upstream's
    /// `kgen.param.constant` of the binder's declaration: the read takes
    /// no storage, a callable binder's included. A pack and a raw parameter
    /// list keep their own readings. `None` for any other binding, and for a name an
    /// inner binding shadows.
    pub(super) fn value_binder_read(&self, name: &str) -> Option<ParamExpr> {
        if !self.is_value_parameter(name)
            || self
                .lookup(name)
                .is_none_or(|ty| ty.binder_read_takes_slot(self.ctx))
        {
            return None;
        }
        self.value_parameter_in_scope(name)
    }

    /// The parameter expression the module constant `name` denotes where a
    /// body reads it, unless a local shadows the name: a folded `Int` is its
    /// literal, an applied constant its application, and a literal its
    /// value. `None` for a constant the elaborator spells by its literal
    /// form.
    pub(super) fn module_constant_value(&self, name: &str) -> Option<ParamExpr> {
        if self.binding_scope(name)? != 0 {
            return None;
        }
        if let Some(applied) = self.comptime_applied.get(name) {
            return Some(applied.clone());
        }
        // A constant whose initializer the check lifted (a display that
        // constructs, a call of a method) is the lifted function's
        // application, bound at the module scope; a local of the name would
        // have shadowed the constant above.
        if let Some((_, lifted)) = self
            .local_comptime_parameters
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .or_else(|| self.installed_comptime_parameter(name))
        {
            return Some(lifted.clone());
        }
        // A folded constant is a value of its declared type
        // (`comptime TWO: Float64 = 2`).
        let declared = |value: CtValue| {
            let context = &self.param_context;
            match self.lookup(name) {
                Some(ty) if !ty.is_int_literal(self.ctx) => context
                    .constant_as(value.clone(), &self.held_type(ty).ok()?)
                    .or_else(|_| context.constant(value)),
                _ => context.constant(value),
            }
            .ok()
        };
        match self.module_constant_entry(name)? {
            ModuleConstant::Applied(applied) => Some(applied.clone()),
            ModuleConstant::Int(n) => declared(CtValue::IntLiteral(n.clone())),
            ModuleConstant::Value(value) => declared(value.clone()),
            ModuleConstant::Literal(literal) => self.compile_dependent_ct_expr(literal).ok(),
        }
    }

    /// The function the compile-time constant `name`, module or local,
    /// folds to, when it is a function's symbol, bare or specialized
    /// (`comptime h = sq`, `comptime g = twice[4]`): a call of `name` calls
    /// it.
    pub(super) fn folded_function_callee(
        &self,
        name: &str,
    ) -> Option<mojito_types::ct::FuncSymbolRef> {
        let expression = self.module_constant_value(name).or_else(|| {
            self.local_comptime_parameters
                .get(self.binding_scope(name)?)?
                .get(name)
                .map(|(_, expression)| expression.clone())
        })?;
        match expression.as_constant()? {
            CtValue::FuncSymbol(function) => Some(function.clone()),
            _ => None,
        }
    }

    /// The table entry the module constant `name` reads from, unless a
    /// nearer binding shadows it: its application, its folded `Int`, its
    /// folded attribute, or its literal initializer, in that order.
    fn module_constant_entry(&self, name: &str) -> Option<ModuleConstant<'_>> {
        if self.module_constant_shadowed(name) {
            return None;
        }
        self.comptime_applied
            .get(name)
            .map(ModuleConstant::Applied)
            .or_else(|| self.comptimes.get(name).map(ModuleConstant::Int))
            .or_else(|| self.module_values.get(name).map(ModuleConstant::Value))
            .or_else(|| {
                self.comptime_literals
                    .get(name)
                    .map(ModuleConstant::Literal)
            })
    }

    /// Whether a module constant `name` has a table entry no nearer
    /// binding shadows.
    pub(super) fn has_module_constant_entry(&self, name: &str) -> bool {
        self.module_constant_entry(name).is_some()
    }

    /// Whether a binding nearer than the module scope (a local, a
    /// parameter) hides the module constant `name`.
    pub(super) fn module_constant_shadowed(&self, name: &str) -> bool {
        self.binding_scope(name).is_some_and(|scope| scope != 0)
    }

    /// The folded integer module constant `name`, an `IntLiteral` or an
    /// `Int`, unless a nearer binding shadows it.
    pub(super) fn module_comptime(&self, name: &str) -> Option<CtValue> {
        if self.module_constant_shadowed(name) {
            return None;
        }
        self.comptimes
            .get(name)
            .cloned()
            .map(CtValue::IntLiteral)
            .or_else(|| {
                self.module_values
                    .get(name)
                    .filter(|value| matches!(value, CtValue::Int(_)))
                    .cloned()
            })
    }

    /// The symbolic value of a module constant's initializer that applies a
    /// function: an application of a module `def` with a declared result to
    /// compile-time arguments, a layout query, an earlier applied constant,
    /// or arithmetic over those. `None` leaves the constant to the ordinary
    /// rejection, so nothing else changes meaning.
    pub(super) fn applied_constant_expr(&self, expr: &Expr) -> Option<ParamExpr> {
        let context = &self.param_context;
        match &expr.kind {
            ExprKind::Int(n) => context.constant(CtValue::IntLiteral(n.clone())).ok(),
            ExprKind::Identifier(name) => self
                .module_comptime(name)
                .and_then(|n| context.constant(n).ok())
                .or_else(|| self.comptime_applied.get(name).cloned()),
            ExprKind::Prefix(PrefixOp::Neg, operand) => {
                context.neg(&self.applied_constant_expr(operand)?).ok()
            }
            ExprKind::Prefix(PrefixOp::Pos, operand) => self.applied_constant_expr(operand),
            ExprKind::Infix(op, left, right) => context
                .infix(
                    *op,
                    &self.applied_constant_expr(left)?,
                    &self.applied_constant_expr(right)?,
                )
                .ok(),
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if kwargs.is_empty() => {
                if !param_args.is_empty() {
                    return None;
                }
                let result = self.module_def_results.get(name)?;
                let meta = MetaTy::value(self.ty_from_anno(result).ok()?.into_ty());
                let args = args
                    .iter()
                    .map(|argument| self.applied_constant_expr(argument))
                    .collect::<Option<Vec<_>>>()?;
                Some(context.apply(name, &args, meta))
            }
            _ => None,
        }
    }

    /// The reference to the trait-valued binder (`Tr: type_of(AnyType)`)
    /// `name` names in an enclosing declaration's scope.
    pub(super) fn trait_valued_binder(&self, name: &str) -> Option<ParamExpr> {
        self.value_parameter_in_scope(name).filter(|parameter| {
            parameter.as_decl_ref().is_some()
                && self
                    .value_type(parameter)
                    .is_some_and(|ty| ty.metatype_traits(self.ctx).is_some())
        })
    }

    /// The typed reference a bare name denotes when it is a value parameter
    /// of an enclosing declaration, innermost first.
    pub(super) fn value_parameter_in_scope(&self, name: &str) -> Option<ParamExpr> {
        let parameter = self
            .param_scopes
            .borrow()
            .values
            .iter()
            .take(self.param_depth())
            .enumerate()
            .rev()
            .find_map(|(level, scope)| scope.get(name).map(|reference| (level, reference.clone())));
        // A local `comptime` binding shadows a parameter of its own body or
        // an enclosing one, not one of a `def` nested below it. A type
        // parameter or local type alias in scope shadows a module one.
        let module_shadowed = self.lookup_tparam(name).is_some();
        let local = self
            .local_comptime_parameters
            .iter()
            .enumerate()
            .rev()
            .find_map(|(depth, scope)| scope.get(name).filter(|_| depth > 0 || !module_shadowed))
            .or_else(|| {
                (!module_shadowed)
                    .then(|| self.installed_comptime_parameter(name))
                    .flatten()
            })
            .filter(|(level, _)| {
                parameter
                    .as_ref()
                    .is_none_or(|(declared, _)| *level >= *declared)
            });
        local
            .map(|(_, expression)| expression.clone())
            .or_else(|| parameter.map(|(_, reference)| reference))
    }

    /// Whether `value` is a bare name of a compile-time value in scope — a
    /// value binder, a `comptime for` index, or a local `comptime` binding of
    /// one — so a `comptime NAME = value` over it is an alias of that
    /// parameter expression, never a type alias.
    pub(super) fn names_value_binder(&self, value: &Expr) -> bool {
        matches!(&value.kind, ExprKind::Identifier(name) if self.value_parameter_in_scope(name).is_some())
    }

    /// Open the scope of a declaration's own binders: its type parameters and,
    /// level for level beside them, its value parameters.
    /// [`Self::pop_param_scope`] closes both, since a value scope deeper than
    /// the type scopes is dead.
    ///
    /// # Errors
    ///
    /// A type parameter a table cannot hold ([`super::table_type`]), with no
    /// scope opened.
    pub(super) fn push_param_scope(&self, decls: &[ParamDecl]) -> Result<(), TypeError> {
        self.push_param_scope_as(decls, type_scope(decls))
    }

    /// [`Self::push_param_scope`] of a declaration with no binder yet.
    pub(super) fn push_empty_param_scope(&self) {
        self.open_param_scope(&[], HashMap::new());
    }

    /// How many declaration scopes are open.
    pub(super) fn param_depth(&self) -> usize {
        self.param_scopes.borrow().types.len()
    }

    /// Close the innermost scope [`Self::push_param_scope`] opened.
    pub(super) fn pop_param_scope(&self) {
        self.param_scopes.borrow_mut().types.pop();
    }

    /// `compile` run with the binders of `decls` open, as a declaration's
    /// own conditions are compiled with its parameters in scope.
    pub(super) fn in_param_scope<R>(
        &self,
        decls: &[ParamDecl],
        compile: impl FnOnce(&Self) -> Result<R, TypeError>,
    ) -> Result<R, TypeError> {
        self.push_param_scope(decls)?;
        let compiled = compile(self);
        self.pop_param_scope();
        compiled
    }

    /// [`Self::push_param_scope`] with the type binders `scope` spells,
    /// as a `comptime` member's own binders are keyed by member.
    pub(super) fn push_param_scope_as(
        &self,
        decls: &[ParamDecl],
        scope: HashMap<String, Ty>,
    ) -> Result<(), TypeError> {
        self.open_param_scope(decls, self.table_scope(scope)?);
        Ok(())
    }

    /// A scope's named types as a table holds them.
    pub(super) fn table_scope(
        &self,
        scope: HashMap<String, Ty>,
    ) -> Result<HashMap<String, TableType>, TypeError> {
        scope
            .into_iter()
            .map(|(name, ty)| Ok((name, self.table_type(ty)?)))
            .collect()
    }

    /// Open the scope of `decls`, whose type binders are `types`.
    fn open_param_scope(&self, decls: &[ParamDecl], types: HashMap<String, TableType>) {
        let mut scopes = self.param_scopes.borrow_mut();
        let depth = scopes.types.len();
        scopes.values.truncate(depth);
        scopes.values.resize_with(depth, HashMap::new);
        scopes.values.push(value_scope(decls));
        scopes.packs.truncate(depth);
        scopes.packs.resize_with(depth, HashMap::new);
        scopes.packs.push(pack_scope(decls));
        scopes.types.push(types);
    }

    /// The list a type pack `decl` binds when its argument forwards a pack
    /// whole (`Len[*Ts]`): the forwarding declaration's own pack, or a list
    /// computed from packs (`*Ts.reverse()`). `None` for any other binding.
    pub(super) fn forwarded_type_pack(
        &self,
        decl: &ParamDecl,
        argument: &TyArg,
    ) -> Option<ParamExpr> {
        let (ParamDecl::Type { variadic: true, .. }, TyArg::Ty(ty)) = (decl, argument) else {
            return None;
        };
        let ty = self.asked(ty);
        if let Some(list) = ty.list_spread(self.ctx) {
            return self.seam.param(list).ok();
        }
        self.pack_list_reference(ty)
    }

    /// The list a type pack still a parameter (`*Ts`) binds, the reference
    /// to its list binder (`Ts.values`). `None` for any other type.
    pub(super) fn pack_list_reference(&self, pack: AstType) -> Option<ParamExpr> {
        let binder = pack.pack_binder(self.ctx)?.reference().ok()?;
        let held = pack.dyn_cast::<ParamType>(self.ctx)?;
        let ParamTypeBody::Binder {
            bounds,
            trait_param,
            ..
        } = &held.0
        else {
            return None;
        };
        let trait_param = trait_param
            .as_ref()
            .map(PayloadBinder::reference)
            .transpose()
            .ok()?;
        Some(self.type_pack_reference(&binder, bounds, trait_param.as_ref()))
    }

    /// The list reference of the type pack binder `binder`, bounded by
    /// `bounds` or by the trait-valued binder `trait_param`: its
    /// declaration's in scope ([`Self::pack_reference`]), whose meta-type
    /// names the trait binder a use's type parameter may not carry, else
    /// one built from the bound ([`MetaTy::type_pack_of`]).
    pub(super) fn type_pack_reference(
        &self,
        binder: &ParamRef,
        bounds: &[String],
        trait_param: Option<&ParamRef>,
    ) -> ParamExpr {
        self.pack_reference(&binder.name)
            .filter(|found| {
                found
                    .as_decl_ref()
                    .is_some_and(|found| found.id == binder.id)
            })
            .unwrap_or_else(|| {
                self.param_context.decl_ref(
                    binder.id.clone(),
                    binder.name.trim_start_matches('*'),
                    mojito_types::param_expr::MetaTy::type_pack_of(bounds, trait_param),
                )
            })
    }

    /// The parameter-list reference a bare name denotes when it is a
    /// variadic value pack of an enclosing declaration that no local
    /// `comptime` binding shadows: the list binder (`vs.values`) the name's
    /// visible `ParameterList[T, vs.values]` binder names.
    pub(super) fn value_pack_in_scope(&self, name: &str) -> Option<ParamExpr> {
        self.visible_pack_list(name, LangItem::ParameterList.linked())
    }

    /// The parameter-list reference a bare name denotes when it is a
    /// variadic type pack of an enclosing declaration that no local
    /// `comptime` binding shadows: the list binder (`Ts.values`) the name's
    /// visible `TypeList[Tr, Ts.values]` binder names.
    pub(super) fn type_pack_in_scope(&self, name: &str) -> Option<ParamExpr> {
        self.visible_pack_list(name.trim_start_matches('*'), LangItem::TypeList.linked())
    }

    /// The list binder a bare name's visible pack binder names, when the
    /// innermost value parameter the name denotes is a pack's visible
    /// binder whose type is the bundled `list_struct[_, <list>]`.
    fn visible_pack_list(&self, name: &str, list_struct: &str) -> Option<ParamExpr> {
        let visible = self.value_parameter_in_scope(name)?;
        visible.as_decl_ref()?;
        let applied = self.value_type(&visible)?;
        let applied = applied.dyn_cast::<StructType>(self.ctx)?;
        match applied.args.as_slice() {
            [_, PayloadTyArg::Val(list)] if applied.symbol == list_struct => self
                .seam
                .param(*list)
                .ok()
                .filter(|list| list.as_decl_ref().is_some()),
            _ => None,
        }
    }

    /// The value `Self.<name>` denotes: the instance's bound value inside a
    /// per-instantiation clone, else the template's own symbolic binder
    /// ([`Self::self_param_expr`]).
    pub(super) fn self_param_value(&self, name: &str) -> Option<TyArg> {
        if let Some(arguments) = self.self_view_arguments()
            && arguments.len() >= self.self_decls.len()
            && let Some(index) = self
                .self_decls
                .iter()
                .position(|d| d.name() == name && matches!(d, ParamDecl::Value { .. }))
            && let Some(bound) = ParamDecl::source_argument(&self.self_decls, &arguments, index)
            && (bound.as_value().is_some() || bound.type_list_elements().is_some())
        {
            return Some(bound.clone());
        }
        self.self_param_expr(name).map(TyArg::expr)
    }

    /// The template's own binder `Self.<name>` reads: a value binder's
    /// reference, or a type binder's shape.
    pub(super) fn self_param_expr(&self, name: &str) -> Option<ParamExpr> {
        let type_shape = |ty: Ty| self.param_context.type_shape(ty);
        self.self_decls
            .iter()
            .find_map(|decl| match decl {
                // `Self.values` names the struct's value pack unstarred too.
                ParamDecl::Value {
                    name: n,
                    ty,
                    variadic,
                    ..
                } if n == name || (*variadic && n.trim_start_matches('*') == name) => {
                    // A pack's elements are its list binder's.
                    match ParamDecl::pack_list(&self.self_decls, decl) {
                        Some(list @ ParamDecl::Value { ty, .. }) => {
                            Some(value_parameter_expr(list, ty))
                        }
                        Some(list @ ParamDecl::Type { .. }) => type_parameter(list).map(type_shape),
                        Some(ParamDecl::Origin { .. }) => None,
                        None => Some(value_parameter_expr(decl, ty)),
                    }
                }
                // `Self.Ts` names the struct's pack by its unstarred spelling.
                ParamDecl::Type {
                    name: n, variadic, ..
                } if n == name || (*variadic && n.trim_start_matches('*') == name) => {
                    type_parameter(decl).map(type_shape)
                }
                _ => None,
            })
            // `Self.o` is the struct's origin binder, a value of its `Origin`
            // type as upstream's is; the argument view holds no origin.
            .or_else(|| {
                self.self_origin_value(name)
                    .map(|(decl, ty)| value_parameter_expr(decl, &ty))
            })
    }

    /// The struct origin binder `Self.name` names, with the type of its
    /// value ([`ParamDecl::origin_value_ty`]).
    pub(super) fn self_origin_value(&self, name: &str) -> Option<(&ParamDecl, Ty)> {
        self.enclosing_param_decls
            .iter()
            .filter(|decl| decl.is_origin() && decl.name() == name)
            .find_map(|decl| decl.origin_value_ty().map(|ty| (decl, ty)))
    }

    /// The type value a name (with bracket arguments) denotes, `None` when
    /// the name is not a type at all. Any other resolution failure — a
    /// misspelled argument, a field in a value slot — is the diagnostic.
    pub(super) fn ty_value_from_name(
        &self,
        name: &str,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<Option<CtValue>, TypeError> {
        Ok(self.applied_type_value(name, args)?.map(|(value, _)| value))
    }

    /// The type value `name[args]` names, beside what each of its bracket
    /// arguments bound to; `None` when `name` names no type.
    pub(super) fn applied_type_value(
        &self,
        name: &str,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<Option<(CtValue, DeclaredAttributes)>, TypeError> {
        if args.is_empty() {
            // A type value names the nominal `String`, not the compile-time
            // literal type a `[text: String]` value parameter binds.
            if let Some(ty) = scalar_type_name(name).filter(|ty| !ty.is_string_literal()) {
                return Ok(Some((CtValue::Type(ty), DeclaredAttributes::default())));
            }
            if name == "None" {
                return Ok(Some((
                    CtValue::Type(Ty::none()),
                    DeclaredAttributes::default(),
                )));
            }
        }
        match self.applied_type(name, args) {
            Ok((ty, attributes)) => Ok(Some((CtValue::Type(ty), attributes))),
            // An unknown argument (`List[Foo]`) is the diagnostic.
            Err(TypeError::UnknownType(unknown)) if unknown == name => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// The type value the application `expr` names, beside what each of
    /// its bracket arguments bound to: a type's application, or an element
    /// of a reflected field-type list a local `comptime` binds (`types[i]`
    /// over `comptime types = reflect[P].field_types()`). `None` when
    /// `expr` names no type.
    pub(super) fn type_application_value(
        &self,
        expr: &Expr,
    ) -> Option<Result<(CtValue, DeclaredAttributes), TypeError>> {
        if let Some(reflected) = self.reflected_type_element(expr) {
            return Some(reflected.map(|ty| (CtValue::Type(ty), DeclaredAttributes::default())));
        }
        let (name, args) = self.parameter_application(expr)?;
        self.applied_type_value(name, &args).transpose()
    }

    /// Whether `name` is one of the enclosing struct's own parameters: its
    /// declared parameters, or — inside a value specialization's clone, whose
    /// body may still spell a baked value parameter bare — the template's.
    pub(super) fn is_enclosing_struct_param(&self, name: &str) -> bool {
        let declares = |decls: &[ParamDecl]| {
            decls
                .iter()
                .any(|decl| decl.name().trim_start_matches('*') == name)
        };
        if declares(&self.self_decls) {
            return true;
        }
        let Some((struct_name, _)) = self
            .self_type()
            .filter(|ty| !ty.is_simd())
            .and_then(mojito_types::types::nominal_parts)
        else {
            return false;
        };
        mojito_symbol::symbol::specialization_template(struct_name)
            .and_then(|template| self.structs.get(template))
            .is_some_and(|info| declares(&info.decls()))
    }

    /// Upstream's rejection of `Self.<field>` in a compile-time position:
    /// the enclosing struct declares that field, and a field needs an
    /// instance.
    pub(super) fn instance_field_without_instance(&self, field: &str) -> Option<TypeError> {
        let self_row = self.self_ty.as_ref()?;
        let self_ty = self_row.ty();
        let (name, _) =
            mojito_types::types::nominal_parts(self_ty).filter(|_| !self_ty.is_simd())?;
        self.structs
            .get(name)
            .is_some_and(|info| info.declared_field_names.iter().any(|f| f == field))
            .then(|| TypeError::InstanceFieldWithoutInstance {
                field: field.to_string(),
                ty: self_row.handle().display(self.printer()).to_string(),
            })
    }

    /// The folded parameter expression [`Self::fold_ct_expr`] hands out.
    fn fold_ct(&self, expr: &Expr, recording: Recording) -> Result<ParamExpr, TypeError> {
        let built = self.build_ct(expr, recording)?;
        self.param_context.fold(&built).map_err(param_error)
    }

    /// The parameter expression of `expr`; see
    /// [`Self::compile_dependent_ct_expr`]. A member read's object is built
    /// once for all of the read's readers ([`Self::with_member_object`]).
    fn build_ct(&self, expr: &Expr, recording: Recording) -> Result<ParamExpr, TypeError> {
        if recording == Recording::Silent
            && let Some(built) = self.built_member_object(expr)
        {
            return built;
        }
        let built = match &expr.kind {
            ExprKind::Member { object, .. } => {
                self.with_member_object(object, || self.build_ct_expr(expr, recording))
            }
            _ => self.build_ct_expr(expr, recording),
        };
        if recording == Recording::Silent {
            self.keep_member_object(expr, &built);
        }
        built
    }

    /// The parameter expression of `expr`, built by the arm its shape
    /// selects ([`Self::build_ct`]).
    fn build_ct_expr(&self, expr: &Expr, recording: Recording) -> Result<ParamExpr, TypeError> {
        let context = &self.param_context;
        let record = recording == Recording::Record;
        let build = |expr: &Expr| self.build_ct(expr, recording);
        match &expr.kind {
            _ if let Some(read) = self.display_read(expr) => read,
            // A parametric value's application, recorded for a bracket
            // argument the emitter reads as a value.
            _ if let Some(value) = self.parametric_value_application(expr) => {
                let value = value?;
                if record {
                    self.record_member_value(expr.source_span(), value.clone());
                }
                Ok(value)
            }
            // `IsTrivially*[T]`, and a predicate alias applied to its
            // arguments: the `Bool` proposition the constraint compiler
            // reads the same spelling as.
            _ if let Some(trivial) = self.trivial_predicate_value(expr) => trivial,
            _ if let Some(applied) = self.predicate_alias_value(expr) => applied,
            ExprKind::Int(n) => self.ct_param(CtValue::IntLiteral(n.clone())),
            ExprKind::Float(value) => self.ct_param(CtValue::FloatLiteral(value.clone())),
            ExprKind::Bool(b) => self.ct_param(CtValue::Bool(*b)),
            ExprKind::None => self.ct_param(CtValue::None),
            ExprKind::Str(s) => self.ct_param(CtValue::Str(s.clone())),
            ExprKind::FunctionType(_) | ExprKind::GeneratorType { .. } => {
                Ok(context.type_shape(self.callable_type_operand(expr, recording)?))
            }
            ExprKind::Identifier(name) => {
                self.instantiate_constrained_constant(name)?;
                self.build_ct_name(name, recording)
            }
            // Upstream's bracketed attribute (`` __mlir_attr[`8`, ` : index`] ``),
            // unless a binding shadows the name.
            _ if let Some((name, args)) = expr.bracket_application()
                && name == "__mlir_attr"
                && !self.binds(name) =>
            {
                self.mlir_bracket_attribute(&args, recording)
            }
            // A bracket over a module function is its specialization's
            // symbol (`twice[4]`), a value of the instance's function type.
            _ if let Some(specialized) = self.function_specialization_symbol(expr) => {
                let (ty, symbol) = specialized?;
                context
                    .constant_as(CtValue::FuncSymbol(symbol), &ty)
                    .map_err(param_error)
            }
            _ if let Some(applied) = self.type_application_value(expr) => {
                let (ty, attributes) = applied?;
                if record {
                    self.record_declared_attributes(expr.source_span(), &attributes);
                }
                self.ct_param(ty)
            }
            // The length of a pack that is still a parameter, which the
            // instance's elements fix (a collector's `args.__len__()`).
            _ if let Some(length) = self.pack_length_query(expr) => Ok(length),
            // `Int(3)`: a scalar conversion of a compile-time value, which is
            // the declared type's ordinary literal materialization. It makes
            // `Array[Int, Int(3)]` and `Array[Int, 3]` one type.
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if kwargs.is_empty()
                && param_args.is_empty()
                && args.len() == 1
                && scalar_type_name(name).is_some_and(|ty| {
                    ty.is_int() || ty.is_uint() || ty.is_float64() || ty.is_bool()
                }) =>
            {
                let target = scalar_type_name(name).expect("guard established a scalar type");
                self.scalar_conversion(expr, name, &target, &build(&args[0])?)
            }
            // A vector alias's construction (`U256(0)`, `Int32(n)`, `V(5, 6)`
            // over `comptime V = SIMD[DType.int32, 2]`) is the application of
            // the `SIMD` initializer its call check resolved.
            ExprKind::Call {
                name,
                param_args,
                kwargs,
                ..
            } if param_args.is_empty()
                && kwargs.is_empty()
                && self.names_vector_alias(name)
                && let Some(applied) = self.called_application(expr) =>
            {
                Ok(applied)
            }
            _ if let Some(frozen) = self.frozen_enum_case(expr) => self.ct_param(frozen?),
            // A tuple or list display is its literal constructor's
            // application at its natural type.
            _ if let Some(applied) = self.display_application(expr, None) => applied,
            // An element of the struct's own type pack, spelled `Self.Ts[0]`
            // or as its `TypeList` member `Self.Ts.__getitem_param__[0]`:
            // that `__getitem_param__`, at an index that may read an earlier
            // member (`Self.Ts[Self.width - 1]`).
            ExprKind::Index { object, index }
                if let Some(pack) = self.type_pack_subscripted(object) =>
            {
                Ok(context
                    .type_shape(self.held_type(self.type_pack_element(&pack, &build(index)?)?)?))
            }
            // An element of a value pack (`vs[0]`): `param_list.get` over the
            // list binder its visible `ParameterList` binder names.
            ExprKind::Index { object, index } if let Some(pack) = self.value_pack_named(object) => {
                context.list_get(&pack, &build(index)?).map_err(param_error)
            }
            // An element of a reflected list (`NAMES[1]` over `comptime
            // NAMES = reflect[P].field_names()`): `param_list.get` over the
            // query's answer, a field name the `StaticString` upstream's
            // list of `StaticString`s holds.
            ExprKind::Index { object, index }
                if let Ok(Some((query, list))) = self.reflection_list(object) =>
            {
                // A field type is the list's element type, which over a
                // generic struct's own fields is their selection.
                if query == mojito_types::param_expr::ReflectQuery::FieldTypes {
                    return Ok(context.type_shape(self.reflection_list_get(&list, &build(index)?)?));
                }
                let list = self.expr_param(&list)?;
                let element = context
                    .list_get(&list, &build(index)?)
                    .map_err(param_error)?;
                if query != mojito_types::param_expr::ReflectQuery::FieldNames {
                    return Ok(element);
                }
                let name = context
                    .field(
                        &element,
                        mojito_types::ct::LITERAL_VALUE_MEMBER,
                        self.string_meta()?,
                    )
                    .map_err(param_error)?;
                self.static_string_of(name)
            }
            // An element of a raw list a constant or a member denotes
            // (`l[i]` of a requested local, `Self.values[0]`):
            // `param_list.get` over the list's expression.
            ExprKind::Index { object, index }
                if let Ok(list) = build(object)
                    && matches!(list.meta(), MetaTy::ParamList(_)) =>
            {
                context.list_get(&list, &build(index)?).map_err(param_error)
            }
            // A member application through a type (`TypeList.of[Trait=
            // AnyType, Int]`, `ParameterList.of[...]`).
            ExprKind::Index { object, .. } | ExprKind::MultiIndex { object, .. }
                if matches!(object.kind, ExprKind::Member { .. })
                    && let Some(ty) = self.member_type_operand(expr) =>
            {
                Ok(context.type_shape(ty))
            }
            // A type member read through a type or a construction of one
            // (`T.plugin`, `CompilationTarget.current().stdlib_plugin`).
            ExprKind::Member { .. } if let Some(ty) = self.member_type_operand(expr) => {
                Ok(context.type_shape(ty))
            }
            // `DType.int`: a compile-time element-type value, as it appears
            // in a `dtype: DType` argument (`_StridedRange[DType.int]`).
            ExprKind::Member { object, field }
                if matches!(&object.kind, ExprKind::Identifier(name) if name == LangItem::DType.linked())
                    && let Some(dtype) = Dtype::from_name(field) =>
            {
                self.ct_param(mojito_types::types::dtype_value(dtype))
            }
            // Upstream's KGEN types (`comptime KS = __mlir_type.`!kgen.string``)
            // and untyped attributes (`` __mlir_attr.`#pop.fmf<fast>` ``).
            ExprKind::Member { object, field }
                if let Some(built) = self.mlir_member(object, field) =>
            {
                built
            }
            // A compile-time literal's `value` parameter (`comptime none =
            // "None".value`, `(4).value`), or a `StringLiteral` value
            // parameter's (`s.value`), which each instance closes.
            ExprKind::Member { object, field }
                if field == mojito_types::ct::LITERAL_VALUE_MEMBER
                    && let Some(literal) = self.literal_operand(object, recording) =>
            {
                context
                    .field(&literal, field, self.string_meta()?)
                    .map_err(param_error)
            }
            ExprKind::Member { object, field } if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self") =>
            {
                if let Some(value) = self.self_param_expr(field) {
                    return Ok(value);
                }
                // A member of the struct's shell, or a trait's requirement
                // read through its own `Self`.
                if let Some(member) = self.type_member_value(object, field) {
                    let member = member?;
                    if record {
                        self.record_member_value(expr.source_span(), member.clone());
                    }
                    return Ok(member);
                }
                // A type member the shell holds (`comptime m = Self.T2`).
                if let Some(ty) = self.self_struct_member(field).and_then(ParamExpr::as_type) {
                    return Ok(context.type_shape(ty.clone()));
                }
                self.self_type_member(field)
                    .map(|ty| context.type_shape(ty))
            }
            // A type member read through a type (`T.Element` over an
            // `Iterator`-bound `T`, `D.Y` over a generator). A struct's
            // parameterized type member read unapplied is its generator.
            ExprKind::Member { object, field }
                if let Some(member) = self.member_through_type(object, field)
                    && !self.reads_type_member_generator(object, field) =>
            {
                Ok(context.type_shape(member))
            }
            // A name no member declares is upstream's attribute fallback,
            // the receiver's `__getattr_param__` call.
            ExprKind::Member { object, field }
                if let Some(spelled) = self.getattr_param_spelling(expr, object, field) =>
            {
                build(&spelled)
            }
            // A field of a struct-typed parameter value (`Self.e.rows`), or
            // a struct parameter of one (`target._mlir_value`).
            ExprKind::Member { object, field }
                if let Some(projection) = self.parameter_value_member(object, field) =>
            {
                projection
            }
            // A type's value member (`T.K`, `A.K`, `B[4].K`): the member read
            // the elaborator answers per instance, recorded for a bracket
            // argument the emitter reads as a value.
            ExprKind::Member { object, field }
                if let Some(member) = self.type_member_value(object, field) =>
            {
                let member = member?;
                if record {
                    self.record_member_value(expr.source_span(), member.clone());
                }
                Ok(member)
            }
            ExprKind::Prefix(PrefixOp::Neg, operand) => {
                self.negated_value(expr, operand, recording)
            }
            ExprKind::Prefix(PrefixOp::Invert, operand) => {
                self.inverted_value(expr, operand, recording)
            }
            // `+operand`: a struct operand applies its `__pos__`, and any
            // other is the operand, as every builtin `__pos__` returns `self`.
            ExprKind::Prefix(PrefixOp::Pos, operand) => {
                let built = self.build_ct(operand, recording)?;
                if self.struct_valued(&built) {
                    return self.struct_operator_value(
                        expr,
                        PrefixOp::Pos.symbol(),
                        &[(operand, PrefixOp::Pos.dunder(), None)],
                        self.bound_operator(expr).is_some(),
                    );
                }
                Ok(built)
            }
            // `not b` over a compile-time `Bool`; any other operand is the
            // ordinary rejection below.
            ExprKind::Prefix(PrefixOp::Not, operand)
                if let Ok(operand) = build(operand)
                    && *operand.meta() == MetaTy::bool() =>
            {
                context.not(&operand).map_err(param_error)
            }
            // `a if c else b`, as upstream's parameter-context emission
            // builds it: both arms merge ([`Self::common_type`], with no
            // run-time materialization), a constant arm converting to the
            // common type, then a closed condition selects one and a
            // symbolic one is the selection over both.
            ExprKind::IfExpr {
                cond,
                then_branch,
                else_branch,
            } if let Ok(condition) = build(cond)
                && *condition.meta() == MetaTy::bool() =>
            {
                let then_value = build(then_branch)?;
                let else_value = build(else_branch)?;
                let common = match (then_value.meta().as_value(), else_value.meta().as_value()) {
                    (Some(left), Some(right)) => {
                        let (left, right) = (self.type_handle(left)?, self.type_handle(right)?);
                        let common = self.common_type(left, right, None)?;
                        Some(self.held_type(common.into_result(self.printer(), left, right)?)?)
                    }
                    _ => None,
                };
                let arm = |value: ParamExpr| -> Result<ParamExpr, TypeError> {
                    match (value.as_constant(), common.as_ref()) {
                        (Some(constant), Some(ty)) if !value.meta().is_value_of(ty) => constant
                            .clone()
                            .materialize_as(ty)
                            .map_or(Ok(value), |converted| self.ct_param(converted)),
                        _ => Ok(value),
                    }
                };
                let (then_value, else_value) = (arm(then_value)?, arm(else_value)?);
                match condition.as_bool() {
                    Some(true) => Ok(then_value),
                    Some(false) => Ok(else_value),
                    None => context
                        .op(
                            mojito_types::param_expr::ParamOp::Cond,
                            &[condition, then_value, else_value],
                        )
                        .map_err(param_error),
                }
            }
            // `a and b` / `a or b`: the operand `Bool(a)` selects
            // ([`Self::short_circuit_value`]).
            ExprKind::Infix(op @ (InfixOp::And | InfixOp::Or), left, right)
                if let Ok(left_built) = build(left)
                    && let Ok(right_built) = build(right) =>
            {
                self.short_circuit_value(*op, (left, &left_built), (right, &right_built))
            }
            ExprKind::Infix(op, left, right) => self.infix_value(expr, *op, left, right, recording),
            _ => self.build_ct_rest(expr, recording),
        }
    }

    /// The parameter expression of `-operand`, the negation `expr` spells:
    /// a closed operand folds, a struct one applies its `__neg__`
    /// ([`Self::struct_operator_value`]), any other is the negation.
    fn negated_value(
        &self,
        expr: &Expr,
        operand: &Expr,
        recording: Recording,
    ) -> Result<ParamExpr, TypeError> {
        let built = self.build_ct(operand, recording)?;
        if self.struct_valued(&built) {
            return self.struct_operator_value(
                expr,
                PrefixOp::Neg.symbol(),
                &[(operand, PrefixOp::Neg.dunder(), None)],
                self.bound_operator(expr).is_some(),
            );
        }
        match built.as_constant() {
            Some(value) => mojito_types::param_expr::fold::fold_neg(value)
                .map_err(param_error)
                .and_then(|value| self.ct_param(value)),
            None => self.param_context.neg(&built).map_err(param_error),
        }
    }

    /// The parameter expression of `~operand`, the inversion `expr` spells:
    /// a closed operand folds, a struct one applies its `__invert__`
    /// ([`Self::struct_operator_value`]), a `Bool` one applies its
    /// `__invert__`, and any other is `operand ^ -1`, `SIMD.__invert__`'s
    /// builtin body as upstream folds it.
    fn inverted_value(
        &self,
        expr: &Expr,
        operand: &Expr,
        recording: Recording,
    ) -> Result<ParamExpr, TypeError> {
        let built = self.build_ct(operand, recording)?;
        if self.struct_valued(&built) {
            return self.struct_operator_value(
                expr,
                PrefixOp::Invert.symbol(),
                &[(operand, PrefixOp::Invert.dunder(), None)],
                self.bound_operator(expr).is_some(),
            );
        }
        if let Some(value) = built.as_constant() {
            return mojito_types::param_expr::fold::fold_invert(value)
                .map_err(param_error)
                .and_then(|value| self.ct_param(value));
        }
        // A `Bool`'s is its `__invert__`, whose builtin body xors the
        // storage with `True`; a body that does not fold yet is that xor.
        if self.bool_valued(&built) {
            return match self.operator_application(&dunder_call(
                expr,
                operand,
                PrefixOp::Invert.dunder(),
                None,
                self.bound_operator(expr).is_some(),
            )) {
                Some((application, false)) => Ok(application),
                _ => self.param_context.not(&built).map_err(param_error),
            };
        }
        let minus_one = self.ct_param(CtValue::IntLiteral(
            mojito_common::literal::IntLiteral::from(-1i64),
        ))?;
        self.param_context
            .infix(InfixOp::BitXor, &built, &minus_one)
            .map_err(param_error)
    }

    /// The parameter expression of `left op right`, which `expr` spells:
    /// closed operands fold through the shared folder; a residual operand
    /// builds the canonical expression, so `Self.n + 1` stays symbolic in a
    /// template. A struct operand applies the operator's dunder on the
    /// left operand, else its reflected dunder on the right one
    /// ([`Self::struct_operator_value`]), as Mojo's parser spells `a + b`
    /// as `a.__add__(b)`.
    fn infix_value(
        &self,
        expr: &Expr,
        op: InfixOp,
        left: &Expr,
        right: &Expr,
        recording: Recording,
    ) -> Result<ParamExpr, TypeError> {
        let left_built = self.build_ct(left, recording)?;
        let rooted = self.rooted_contextual_operand(&left_built, right);
        let right = rooted.as_ref().unwrap_or(right);
        let right_built = self.build_ct(right, recording)?;
        // A `SIMDLength` after a vector or a literal converts to the left
        // operand's type, as it does at run time (`2 * w` is `2 * Int(w)`):
        // its lane count, upstream's `SIMD.__init__(SIMDLength)` folded.
        let numeric = |built: &ParamExpr| {
            self.value_type(built)
                .is_some_and(|ty| ty.is_simd(self.ctx) || ty.is_int_literal(self.ctx))
        };
        let converted = self.is_simd_length_value(&right_built) && numeric(&left_built);
        let right_built = if converted {
            mojito_types::types::simd_length_image(&self.param_context, &right_built)
                .map_err(param_error)?
        } else {
            right_built
        };
        let struct_operand =
            |built: &ParamExpr| self.struct_valued(built) || self.literal_construction(built);
        // A `SIMD` or `Bool` operand applies its dunder too, as the pin
        // spells `v < w` as `v.__lt__(w)` and `b & c` as `b.__and__(c)`. Closed operands fold through the shared folder,
        // the value the dunder's application evaluates to; a converted
        // `SIMDLength` operand is its image, which no spelled receiver is.
        let simd_dunder = !converted
            && (left_built.as_constant().is_none() || right_built.as_constant().is_none());
        let dunder_operand = |built: &ParamExpr| {
            struct_operand(built)
                || (simd_dunder && (self.simd_valued(built) || self.bool_valued(built)))
        };
        if dunder_operand(&left_built) || dunder_operand(&right_built) {
            // The operator applies the dunder its check bound, forward or
            // reflected, as upstream's parser spells it as the call its
            // check resolved; an occurrence with no bound call tries the
            // forward dunder, then the reflected one.
            let bound = self.bound_operator(expr);
            let mut candidates = Vec::new();
            if bound.is_none_or(|reflected| !reflected)
                && (bound.is_some() || dunder_operand(&left_built))
                && let Some(dunder) = op.dunder()
            {
                candidates.push((left, dunder, Some(right)));
            }
            if bound.is_none_or(|reflected| reflected)
                && (bound.is_some() || dunder_operand(&right_built))
                && let Some(dunder) = op.right_operand_dunder()
            {
                candidates.push((right, dunder, Some(left)));
            }
            // A `SIMD` or `Bool` operator is its dunder's application: a builtin
            // dunder's folded body, the node the shared folder builds
            // (`v < w`, `v + w`), and any other dunder's call (`v // w`). A
            // builtin body that does not fold over the operands yet (a
            // signature `SIMD`'s own module checks before its bodies fold)
            // and a dunder no call applies keep the folder's node. A
            // `Bool` builtin dunder not folded yet stays its application,
            // so a builtin body over it (`__eq__`'s `~(self != rhs)`)
            // folds after it does.
            // The dunder applies to the operands built above, a converted
            // `SIMDLength` operand built again as itself.
            let mut built = vec![(left, &left_built)];
            if !converted {
                built.push((right, &right_built));
            }
            if !struct_operand(&left_built) && !struct_operand(&right_built) {
                let bools = self.bool_valued(&left_built) && self.bool_valued(&right_built);
                let applied = self.with_built_operands(&built, || {
                    candidates.iter().find_map(|(receiver, dunder, operand)| {
                        self.operator_application(&dunder_call(
                            expr,
                            receiver,
                            dunder,
                            *operand,
                            bound.is_some(),
                        ))
                    })
                });
                return match applied {
                    Some((application, unfolded)) if !unfolded || bools => Ok(application),
                    _ => self.fold_infix(op, &left_built, &right_built),
                };
            }
            let applied = self.with_built_operands(&built, || {
                self.struct_operator_value(expr, op.symbol(), &candidates, bound.is_some())
            });
            // A `SIMDLength` before a vector or a literal, under an operator
            // `SIMDLength` declares no dunder for, converts to the right
            // operand's type, whose reflected dunder takes it (`n // 2` is
            // `Int(2).__rfloordiv__(Int(n))`).
            if applied.is_err() && self.is_simd_length_value(&left_built) && numeric(&right_built) {
                let left_built =
                    mojito_types::types::simd_length_image(&self.param_context, &left_built)
                        .map_err(param_error)?;
                return self.fold_infix(op, &left_built, &right_built);
            }
            return applied;
        }
        self.fold_infix(op, &left_built, &right_built)
    }

    /// The parameter expression of `left op right` over built non-struct
    /// operands: closed ones fold through the shared folder, and a residual
    /// one builds the canonical expression.
    fn fold_infix(
        &self,
        op: InfixOp,
        left_built: &ParamExpr,
        right_built: &ParamExpr,
    ) -> Result<ParamExpr, TypeError> {
        match (left_built.as_constant(), right_built.as_constant()) {
            (Some(left), Some(right)) => {
                mojito_types::param_expr::fold::fold_comparison(op, left, right)
                    .map_err(param_error)
                    .and_then(|value| self.ct_param(value))
            }
            _ => self
                .param_context
                .infix(op, left_built, right_built)
                .map_err(param_error),
        }
    }

    /// The compile-time value of `left and right` or `left or right`, each
    /// operand its expression and its built value, as upstream folds the
    /// operator to `POC::Cond` on `Bool(left)`: `and` selects `right` when
    /// `left` is true and `left` otherwise, `or` the reverse. Operands with a
    /// common type ([`Self::common_type`]) give that type, a constant
    /// converting to it; any other pair gives the selected operand's
    /// `Bool`. A symbolic operand's `Bool` is
    /// its `__bool__` application ([`Self::truth_value`]).
    fn short_circuit_value(
        &self,
        op: InfixOp,
        (left_expr, left): (&Expr, &ParamExpr),
        (right_expr, right): (&Expr, &ParamExpr),
    ) -> Result<ParamExpr, TypeError> {
        // Upstream coerces the operands to each other, as the run-time
        // operator types them; operands with no common type each become
        // their `Bool`.
        let common = match (left.meta().as_value(), right.meta().as_value()) {
            (Some(left_ty), Some(right_ty)) => match self.common_type(
                self.type_handle(left_ty)?,
                self.type_handle(right_ty)?,
                None,
            )? {
                super::operators::CommonType::Common(ty) => Some(self.held_type(ty)?),
                _ => None,
            },
            _ => None,
        };
        let convert = |value: &ParamExpr, ty: &Ty| -> Result<ParamExpr, TypeError> {
            match value.as_constant() {
                Some(constant) if !value.meta().is_value_of(ty) => constant
                    .clone()
                    .materialize_as(ty)
                    .ok_or_else(|| TypeError::TypeMismatch {
                        expected: ty.to_string(),
                        found: constant.to_string(),
                        context: format!("compile-time operand of '{}'", op.symbol()),
                    })
                    .and_then(|value| self.ct_param(value)),
                None if !value.meta().is_value_of(ty) => Err(TypeError::NotComptime(format!(
                    "compile-time operand of '{}' converting a symbolic '{}' value to '{ty}'",
                    op.symbol(),
                    value.meta()
                ))),
                _ => Ok(value.clone()),
            }
        };
        let condition = self.truth_value(op, left_expr, left)?;
        let take_right = |truth: bool| truth == (op == InfixOp::And);
        let (left, right) = match (common.as_ref(), condition.as_bool()) {
            (Some(ty), Some(truth)) => {
                return convert(if take_right(truth) { right } else { left }, ty);
            }
            (None, Some(truth)) if take_right(truth) => {
                return self.truth_value(op, right_expr, right);
            }
            (None, Some(_)) => return Ok(condition),
            (Some(ty), None) => (convert(left, ty)?, convert(right, ty)?),
            (None, None) => (condition.clone(), self.truth_value(op, right_expr, right)?),
        };
        let (then, orelse) = if op == InfixOp::And {
            (right, left)
        } else {
            (left, right)
        };
        self.param_context
            .op(
                mojito_types::param_expr::ParamOp::Cond,
                &[condition, then, orelse],
            )
            .map_err(param_error)
    }

    /// `Bool(value)`, the test of a compile-time `and`/`or` whose operand
    /// `expr` built to `value`: a `Bool` is itself, a scalar constant folds
    /// by its truth, and any other value is its `__bool__` application,
    /// which `Bool.__init__` calls and the elaborator folds per instance.
    fn truth_value(
        &self,
        op: InfixOp,
        expr: &Expr,
        value: &ParamExpr,
    ) -> Result<ParamExpr, TypeError> {
        if *value.meta() == MetaTy::bool() {
            return Ok(value.clone());
        }
        if let Some(truth) = value.as_constant().and_then(ct_truth) {
            return Ok(self.param_context.boolean(truth));
        }
        self.bool_application(expr)
            .ok_or_else(|| TypeError::TypeMismatch {
                expected: ScalarKind::Bool.name().to_string(),
                found: value.to_string(),
                context: format!("compile-time operand of '{}'", op.symbol()),
            })
    }

    /// The application of `expr.__bool__()`, a symbolic value's `Bool`.
    fn bool_application(&self, expr: &Expr) -> Option<ParamExpr> {
        let mut call = Expr::new(
            ExprKind::MethodCall {
                object: Box::new(expr.clone()),
                method: "__bool__".to_string(),
                args: Vec::new(),
                kwargs: Vec::new(),
            },
            expr.span,
        );
        call.source.clone_from(&expr.source);
        self.called_application(&call)
    }

    /// The proposition a comparison `expr` of `left` and `right` states
    /// when either builds to a struct value: the `Bool` its operator
    /// method's application folds to ([`Self::infix_value`]) is true, as
    /// the pin decides `where L(n) < L(3)` by the builtin `__lt__`. `None`
    /// when neither operand is a struct value.
    /// Whether `left` and `right` are both `DType` values, which `==` and
    /// `!=` compare as upstream's builtin `DType.__eq__` folds: by the code
    /// each `!kgen.dtype` holds, decided once both are closed.
    fn compares_dtypes(&self, left: &Expr, right: &Expr) -> bool {
        let _lifting = self.lifting_position();
        [left, right].into_iter().all(|operand| {
            self.compile_dependent_ct_expr(operand)
                .ok()
                .and_then(|built| self.value_type(&built))
                .is_some_and(|ty| ty.is_dtype(self.ctx))
        })
    }

    fn struct_comparison(
        &self,
        expr: &Expr,
        left: &Expr,
        right: &Expr,
    ) -> Option<Result<GenericConstraint, TypeError>> {
        let _lifting = self.lifting_position();
        let struct_operand = |operand: &Expr| {
            self.compile_dependent_ct_expr(operand)
                .is_ok_and(|built| self.struct_valued(&built) || self.literal_construction(&built))
        };
        if !struct_operand(left) && !struct_operand(right) {
            return None;
        }
        // A struct value compares through an ordinary operator method (a
        // user `__eq__`) only by running it: the comparison is a value the
        // elaborator evaluates, not a proposition over the operands.
        Some(
            self.compile_dependent_ct_expr(expr)
                .ok()
                .filter(|compared| *compared.meta() == MetaTy::bool())
                .map(|compared| {
                    GenericConstraint::Eq(
                        compared.as_constant().map_or_else(
                            || ConstraintOperand::Expr(compared.clone()),
                            |value| ConstraintOperand::Value(value.clone()),
                        ),
                        ConstraintOperand::Value(CtValue::Bool(true)),
                    )
                })
                .ok_or_else(struct_comparison_rejection),
        )
    }

    /// The application of the first of `candidates`, each a receiver, the
    /// dunder called on it, and its operand, that a compile-time call
    /// applies ([`Self::called_application`]): the operator `symbol` that
    /// `expr` spells over a struct value is its dunder's call. A struct
    /// operand no candidate applies to is no compile-time value, rather
    /// than an arithmetic node over a struct. Each candidate is the call
    /// the operator's check `bound` when it is one ([`dunder_call`]).
    fn struct_operator_value(
        &self,
        expr: &Expr,
        symbol: &str,
        candidates: &[(&Expr, &str, Option<&Expr>)],
        bound: bool,
    ) -> Result<ParamExpr, TypeError> {
        candidates
            .iter()
            .find_map(|(receiver, dunder, operand)| {
                self.called_application(&dunder_call(expr, receiver, dunder, *operand, bound))
            })
            .ok_or_else(|| {
                TypeError::NotComptime(format!(
                    "operator '{symbol}' over a struct value applies no \
                     '@always_inline(\"builtin\")' operator method"
                ))
            })
    }

    /// The parameter expression of a compile-time scalar's storage read, as
    /// an `@always_inline("builtin")` body spells its arithmetic: a
    /// vector's or scalar's `_mlir_value` is the field at its `!kgen.simd`
    /// storage (`struct.extract`), `Int(mlir_value=s)` the `Int` created from its storage `s`
    /// (`struct.create`), `Bool(value=i)` over an `i1` the `Bool` created
    /// from `pop.cast_from_builtin`'s storage (or, over the `i1` an
    /// `index.cmp` folds to, its `Bool`), `b.__mlir_i1__()` the
    /// `pop.cast_to_builtin` of `b`'s storage, and ``__mlir_op.`pop.add`(a, b)`` the operator its op computes
    /// ([`super::builtin_fold::mlir_op_operator`]), ``__mlir_op.`pop.cmp` ``
    /// and ``__mlir_op.`pop.simd.reduce_and` `` (or `reduce_or`) the lane
    /// compare and mask reduction `SIMD`'s comparison bodies fold over
    /// ([`super::builtin_fold::mask_op`]), and the typed
    /// ``__mlir_op.`pop.simd.splat` `` and ``__mlir_op.`pop.cast` `` are
    /// `ParamOp::SimdSplat` and `ParamOp::Cast` at the storage their
    /// `_type=` names, and ``__mlir_op.`kgen.rebind` `` is `ParamOp::Rebind`
    /// at the type its `_type=` names
    /// ([`super::builtin_fold::kgen_rebind_op`]). Between an `Int` and the MLIR builtin `index`,
    /// `x.__mlir_index__()` (`pop.cast_to_builtin`, of an `Int`'s storage,
    /// the `Int`, or an `IntLiteral`) and `Int(mlir_value=i)` over an
    /// `index` (the `Int` created from `pop.cast_from_builtin`'s storage)
    /// are the parameter domain's casts, and `pop.dtype.to_ui8`,
    /// `pop.dtype.from_ui8`, and the `ui8` builtin casts are `DType`'s code
    /// ops ([`super::builtin_fold::dtype_code_op`]). `None` for any other
    /// expression.
    fn scalar_storage_expression(
        &self,
        expr: &Expr,
        recording: Recording,
    ) -> Option<Result<ParamExpr, TypeError>> {
        match &expr.kind {
            _ if let Some((ty, operand)) = super::builtin_fold::kgen_rebind_op(expr) => {
                let ty = self.held_type(self.mlir_result_type(ty).ok()?).ok()?;
                let operand = self.build_ct(operand, recording).ok()?;
                Some(
                    self.param_context
                        .op(
                            ParamOp::Rebind,
                            &[self.param_context.type_shape(ty), operand],
                        )
                        .map_err(param_error),
                )
            }
            _ if let Some((op, ty, operand)) = super::builtin_fold::typed_lane_op(expr) => {
                let ty = self.held_type(self.lane_op_storage(ty)?).ok()?;
                let operand = self.build_ct(operand, recording).ok()?;
                Some(
                    self.param_context
                        .op(op, &[self.param_context.type_shape(ty), operand])
                        .map_err(param_error),
                )
            }
            _ if let Some((op, operands)) = super::builtin_fold::mask_op(expr) => {
                let operands = operands
                    .iter()
                    .map(|operand| self.build_ct(operand, recording).ok())
                    .collect::<Option<Vec<_>>>()?;
                let built = match (op, operands.as_slice()) {
                    (mojito_types::mlir::MlirOp::PopCmp(predicate), [left, right]) => {
                        self.param_context.simd_cmp(predicate, left, right)
                    }
                    (_, [mask]) => match op.lowering() {
                        mojito_types::mlir::MlirLowering::Reduce(reduction) => {
                            self.param_context.simd_reduce(reduction, mask)
                        }
                        _ => return None,
                    },
                    _ => return None,
                };
                Some(built.map_err(param_error))
            }
            _ if let Some((op, operand)) = super::builtin_fold::dtype_code_op(expr) => {
                let operand = self.build_ct(operand, recording).ok()?;
                Some(self.param_context.op(op, &[operand]).map_err(param_error))
            }
            _ if let Some(operator) = super::builtin_fold::mlir_op_operator(expr) => {
                Some(self.build_ct(&operator, recording))
            }
            ExprKind::Member { object, field } if field == mojito_types::ct::MLIR_VALUE_FIELD => {
                let value = self.build_ct(object, recording).ok()?;
                let storage = self.value_type(&value)?.simd_storage(self.ctx)?;
                let storage = self.held_type(storage).ok()?;
                Some(
                    self.param_context
                        .field(&value, field, MetaTy::value(storage))
                        .map_err(param_error),
                )
            }
            ExprKind::MethodCall {
                object,
                method,
                args,
                kwargs,
            } if method == "__mlir_index__" && args.is_empty() && kwargs.is_empty() => {
                let value = match self.build_ct(object, recording) {
                    Ok(value) => value,
                    Err(error) => return Some(Err(error)),
                };
                // A closed `UInt` stores the same bits an `Int` does.
                let value = match value.as_constant() {
                    Some(CtValue::UInt(bits)) => self.ct_param(CtValue::Int(*bits as i64)).ok()?,
                    _ => value,
                };
                if !self.value_type(&value).is_some_and(|ty| {
                    ty.is_int(self.ctx)
                        || self.stores(ty, &Ty::int())
                        || ty.is_int_literal(self.ctx)
                }) {
                    return None;
                }
                Some(
                    self.param_context
                        .cast_to_builtin(&value)
                        .map_err(param_error),
                )
            }
            ExprKind::MethodCall {
                object,
                method,
                args,
                kwargs,
            } if method == "__mlir_i1__" && args.is_empty() && kwargs.is_empty() => {
                let value = self.build_ct(object, recording).ok()?;
                self.value_type(&value)?
                    .is_bool(self.ctx)
                    .then(|| self.param_context.i1_of_bool(&value).map_err(param_error))
            }
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if name == LangItem::Bool.linked()
                && param_args.is_empty()
                && let Some((value, keyword)) = bool_i1_argument(args, kwargs) =>
            {
                let value = self.build_ct(value, recording).ok()?;
                let ty = self.value_type(&value)?;
                if ty.is_i1(self.ctx) {
                    return Some(self.param_context.bool_of_i1(&value).map_err(param_error));
                }
                // The `i1` an `index.cmp` folds to is its `Bool`.
                (keyword && ty.is_bool(self.ctx)).then_some(Ok(value))
            }
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if param_args.is_empty()
                && args.is_empty()
                && let [storage] = kwargs.as_slice()
                && storage.name == "mlir_value" =>
            {
                let target = scalar_type_name(name)?;
                let value = self.build_ct(&storage.value, recording).ok()?;
                let scalar = self.asked(&target);
                if scalar.is_int(self.ctx) && self.is_value_of::<IndexType>(&value) {
                    return Some(self.param_context.int_of_index(&value).map_err(param_error));
                }
                // The parameter domain creates an `Int` or a `UInt` from its
                // `!kgen.scalar` storage over the canonical polynomial.
                if scalar.is_int(self.ctx) || scalar.is_uint(self.ctx) {
                    return self
                        .value_type(&value)
                        .is_some_and(|ty| self.stores(ty, &target))
                        .then(|| {
                            self.param_context
                                .scalar_from_storage(&value)
                                .map_err(param_error)
                        });
                }
                // `Bool(mlir_value=s)` is its initializer's application,
                // which takes only a storage.
                Some(value)
                    .filter(|value| {
                        !scalar.is_bool(self.ctx)
                            && self.is_scalar_value(value)
                            && value.meta().is_value_of(&target)
                    })
                    .map(Ok)
            }
            _ => None,
        }
    }

    /// The `!kgen.simd` storage a typed lane op's `_type=` names: `T`'s
    /// for `T._mlir_type` (`Self._mlir_type`,
    /// `Scalar[Self.dtype]._mlir_type`), read before the struct's own
    /// `comptime` members resolve, or a spelled `!kgen.simd`.
    fn lane_op_storage(&self, attribute: &mojito_ast::ast::ParamArg) -> Option<AstType> {
        if let mojito_ast::ast::ParamArg::Value(Expr {
            kind: ExprKind::Member { object, field },
            ..
        }) = attribute
            && field == "_mlir_type"
            && let Ok(ty) = self.denoted_type(object, "attribute '_type'")
            && let Some(storage) = ty.handle().simd_storage(self.ctx)
        {
            return Some(storage);
        }
        self.mlir_result_type(attribute)
            .ok()
            .filter(|ty| ty.storage_slots(self.ctx).is_some())
    }

    /// The literal whose `value` parameter `object.value` reads: a closed
    /// string, integer, or float literal, or a `StringLiteral` value
    /// parameter.
    fn literal_operand(&self, object: &Expr, recording: Recording) -> Option<ParamExpr> {
        let literal = self.build_ct(object, recording).ok()?;
        self.value_type(&literal)
            .filter(|ty| ty.is_string_literal(self.ctx) || ty.is_numeric_literal(self.ctx))
            .map(|_| literal)
    }

    /// The parameter expression a bare name denotes in a compile-time
    /// position, innermost first: a value parameter or local `comptime`
    /// binding, a module constant, a local `DType` binding, then a type.
    fn build_ct_name(&self, name: &str, recording: Recording) -> Result<ParamExpr, TypeError> {
        // A value parameter of an enclosing declaration is its typed
        // reference: `Buf[n + 1]` stays symbolic in the template. A value
        // binder in scope (a `comptime for` index) shadows a same-named
        // module constant.
        if let Some(reference) = self.value_parameter_in_scope(name) {
            return Ok(reference);
        }
        // A local type alias (`comptime F = Ts[0]`) is the type it names.
        if let Some(ty) = self
            .local_type_aliases
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
        {
            return Ok(self.param_context.type_shape(ty.ty().clone()));
        }
        // A local `comptime` binding of a string literal's KGEN string
        // (`comptime v = "None".value`), of an untyped attribute, or of a
        // closed raw list is inlined.
        if let Some(bound) = self.local_comptime_value(name)
            && (self.reads_literal_value(bound)
                || self.builds_attribute(bound)
                || self.reads_raw_list(bound))
        {
            return self.build_ct(bound, recording);
        }
        // A type parameter in scope shadows a same-named module constant.
        if let Some(ty) = self
            .param_scopes
            .borrow()
            .types
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
        {
            return self.ct_param(CtValue::Type(ty.ty().clone()));
        }
        // An applied constant is its application in a type position,
        // whatever literal the elaborator folded it to.
        if let Some(entry) = self.module_constant_entry(name) {
            return match entry {
                ModuleConstant::Applied(applied) => Ok(applied.clone()),
                ModuleConstant::Int(n) => self.ct_param(CtValue::IntLiteral(n.clone())),
                ModuleConstant::Value(value) => self.ct_param(value.clone()),
                ModuleConstant::Literal(literal) => self.build_ct(literal, recording),
            };
        }
        // A local `comptime` `DType` binding (`comptime c = pick(True)`) is
        // its dtype, known or the expression a template names.
        if let Some(dtype) = self.comptime_dtype(name) {
            return match dtype {
                SimdDtype::Known(dtype) => self.ct_param(mojito_types::types::dtype_value(*dtype)),
                SimdDtype::Expr(expr) => Ok(expr.clone()),
            };
        }
        // The enclosing struct's own parameter is spelled `Self.<name>`
        // inside the body; the bare spelling is upstream's error. Its
        // parameter list reads an earlier type parameter bare.
        if self.is_enclosing_struct_param(name) && self.lookup_tparam(name).is_none() {
            return Err(TypeError::UnqualifiedStructParam(name.to_string()));
        }
        if let Some(generator) = self.alias_generator(name) {
            return Ok(generator);
        }
        // `Self` is the enclosing struct over its own parameters, which a
        // `comptime` member names as its value (`comptime current = Self`).
        if name == "Self"
            && !self.binds(name)
            && let Some(self_ty) = self.self_type()
        {
            return self.ct_param(CtValue::Type(self_ty.clone()));
        }
        if let Some(function) = self.function_symbol_value(name) {
            return function;
        }
        // A module alias declared but not yet registered is an unknown type
        // for now, which the declaration passes wait out.
        self.ty_value_from_name(name, &[])?
            .ok_or_else(|| {
                if self.declared_aliases.contains(name) && !self.comptime_aliases.contains_key(name)
                {
                    TypeError::UnknownType(name.to_string())
                } else {
                    TypeError::NotComptime(name.to_string())
                }
            })
            .and_then(|ty| self.ct_param(ty))
    }

    /// Whether `value` names a module function, a value of its function
    /// type rather than a type alias (`comptime h = sq`): one typed already,
    /// or an overload set not declared yet, which its statement rejects.
    pub(super) fn names_function_value(&self, value: &Expr) -> bool {
        self.function_specialization_symbol(value).is_some()
            || matches!(&value.kind, ExprKind::Identifier(name)
            if self.function_symbol_value(name).is_some()
                || (!self.binds(name)
                    && self.overload_sets.is_function(name)
                    && self.local_comptime_value(name).is_none()))
    }

    /// The type `argument`, solved as `found`, binds the parameter
    /// `expected` at.
    ///
    /// A `def(...)` bound binds from a function's compile-time reference,
    /// inflated to its type ([`Self::inflate_function_argument`]), or from
    /// a type that declares the bound: a run-time value of a function type
    /// (`var f = dbl`, a parameter) or a struct declaring no callable
    /// conformance does not conform, and converts to no type that does, as
    /// at the pin.
    pub(super) fn callable_bound_argument(
        &self,
        func: &str,
        parameter: &str,
        argument: &Expr,
        found: AstType,
        expected: AstType,
    ) -> Result<AstType, TypeError> {
        if let Some(inflated) = self.inflate_function_argument(argument, found, expected)? {
            return Ok(inflated);
        }
        let Some(contract) = expected.callable_bound(self.ctx) else {
            return Ok(found);
        };
        let conforms_by_declaration =
            found.callable(self.ctx).is_some() || found.isa::<StructType>(self.ctx);
        if conforms_by_declaration && self.declared_callable_contract(found).is_none() {
            let printer = self.printer();
            let (contract, found, expected) = (
                contract.display(printer),
                found.display(printer),
                expected.display(printer),
            );
            return Err(TypeError::BadCall {
                func: func.to_string(),
                reason: format!(
                    "value passed to '{parameter}' cannot be converted from '{found}' to \
                     '{expected}', argument type '{found}' does not conform to trait \
                     '{contract}'"
                ),
            });
        }
        Ok(found)
    }

    /// The type a function `argument` names inflates to where it binds the
    /// `def(...)` bound `expected`, as upstream binds `F` in `apply(dbl)`:
    /// the struct its signature names
    /// ([`Self::register_inflated_function`]) applied to the callee's
    /// symbol, bare or bracket-specialized, an overload selected at the
    /// bound's contract, or a capture-free nested `def` or lambda's,
    /// generic or not, applied to its enclosing binders with its own left
    /// open ([`Self::nested_callable_symbol`]). `None` for any other argument,
    /// which binds the bound as it did before.
    pub(super) fn inflate_function_argument(
        &self,
        argument: &Expr,
        found: AstType,
        expected: AstType,
    ) -> Result<Option<AstType>, TypeError> {
        let Some(contract) = expected.callable_bound(self.ctx) else {
            return Ok(None);
        };
        if found.callable(self.ctx).is_none() {
            return Ok(None);
        }
        // A capture-free nested `def` or lambda is its generator applied
        // to the binders in scope where it is declared, which each
        // instance of the enclosing body closes.
        let (signature, callee, nested) =
            match self.callable_value_symbol(argument, &self.held_type(contract)?) {
                Err(_) => return Ok(None),
                Ok(Some((signature, callee))) => (self.held_type(signature)?, callee, false),
                Ok(None) => match self.nested_callable_symbol(argument) {
                    Some(callee) => (self.held_type(found)?, callee, true),
                    None => return Ok(None),
                },
            };
        if !signature.is_function() {
            return Ok(None);
        }
        let inflated = held(self.seam.applied(
            &mojito_symbol::symbol::inflated_function_name(&signature),
            &[TyArg::value(CtValue::FuncSymbol(callee))],
        ))?;
        if !nested && inflated.is_symbolic(self.ctx) {
            return Ok(None);
        }
        self.register_inflated_function(&signature)?;
        Ok(Some(inflated))
    }

    /// The module function `name` read as a compile-time value: its symbol,
    /// `#kgen.func.symbol<@sq>`, typed by its signature, or the pin's
    /// rejection of an overload set, which no bare reference selects. `None`
    /// when `name` names no function a nearer binding leaves visible, or a
    /// generic one, whose bare reference binds no parameters.
    pub(super) fn function_symbol_value(&self, name: &str) -> Option<Result<ParamExpr, TypeError>> {
        if !self.overload_sets.is_function(name)
            || self.is_local_binding(name)
            || self.local_comptime_value(name).is_some()
        {
            return None;
        }
        match self.lookup_value(name)? {
            ScopeValue::Value(ty) if ty.handle().isa::<FuncType>(self.ctx) => Some(
                self.param_context
                    .constant_as(
                        CtValue::FuncSymbol(mojito_types::ct::FuncSymbolRef::bare(name)),
                        ty.ty(),
                    )
                    .map_err(param_error),
            ),
            ScopeValue::Value(_) => None,
            ScopeValue::Overloads(_) => Some(Err(TypeError::OverloadedReference(name.to_string()))),
        }
    }

    /// The function `value` names or specializes read as a compile-time
    /// value, its symbol typed by its signature: a bare function
    /// ([`Self::function_symbol_value`]) or a bracket over one
    /// ([`Self::function_specialization_symbol`]).
    pub(super) fn function_value(&self, value: &Expr) -> Option<Result<ParamExpr, TypeError>> {
        if let ExprKind::Identifier(name) = &value.kind {
            return self.function_symbol_value(name);
        }
        self.function_specialization_symbol(value)
            .map(|specialized| {
                specialized.and_then(|(ty, symbol)| {
                    self.param_context
                        .constant_as(CtValue::FuncSymbol(symbol), &ty)
                        .map_err(param_error)
                })
            })
    }

    /// [`Self::function_value`] at the declared function type of a
    /// `comptime` binding, which selects an overload (`comptime k: def(Int)
    /// thin -> Int = f`) as a callable parameter's type does.
    pub(super) fn annotated_function_value(
        &self,
        annotation: Option<&Expr>,
        value: &Expr,
    ) -> Option<Result<ParamExpr, TypeError>> {
        let symbol = self.function_value(value)?;
        let Some(expected) = annotation
            .and_then(|annotation| self.emit_expr_type(annotation).ok())
            .filter(|expected| expected.handle().isa::<FuncType>(self.ctx))
        else {
            return Some(symbol);
        };
        Some(
            self.callable_value_symbol(value, expected.ty())
                .and_then(|selected| {
                    let Some((actual, symbol)) = selected else {
                        return symbol;
                    };
                    if super::is_unbound_parametric_function(&self.seam, actual)
                        || !self.value_coerces(actual, expected.handle())
                    {
                        return Err(TypeError::TypeMismatch {
                            expected: expected.handle().display(self.printer()).to_string(),
                            found: actual.display(self.printer()).to_string(),
                            context: "comptime initializer".to_string(),
                        });
                    }
                    self.param_context
                        .constant_as(CtValue::FuncSymbol(symbol), expected.ty())
                        .map_err(param_error)
                }),
        )
    }

    /// The module function or static the bracket `expr` specializes read
    /// as a compile-time value (`comptime g = twice[4]`, `comptime g =
    /// S.twice[5]`), or the static it reads bare (`comptime g = S.inc`):
    /// its type at the bound arguments and its symbol, upstream's
    /// `#kgen.func.symbol` of the specialization. `None` when the bracket
    /// applies no module function a nearer binding leaves visible, and no
    /// static of a non-parametric struct, whose symbol names no struct
    /// instance.
    pub(super) fn function_specialization_symbol(
        &self,
        expr: &Expr,
    ) -> Option<Result<(Ty, mojito_types::ct::FuncSymbolRef), TypeError>> {
        let bracket = self
            .static_method_bracket(expr)
            .or_else(|| self.static_method_read(expr));
        let (source, arguments) = if let Some(bracket) = &bracket {
            if !matches!(
                self.static_method_owner(bracket.receiver, bracket.method),
                Some((_, false))
            ) {
                return None;
            }
            (
                super::CallableValueSource::Static {
                    owner: &bracket.owner,
                    method: bracket.method,
                    receiver: &[],
                },
                std::borrow::Cow::Borrowed(&bracket.arguments[..]),
            )
        } else {
            let (name, arguments) = expr.bracket_application()?;
            if !self.overload_sets.is_function(name)
                || self.is_local_binding(name)
                || self.local_comptime_value(name).is_some()
                || !self.names_function(name)
            {
                return None;
            }
            (super::CallableValueSource::Binding(name), arguments)
        };
        let specialized =
            self.specialized_callable_value(&expr.source_span(), source, &arguments, None, false);
        specialized.transpose().map(|specialized| {
            specialized.map(|(ty, arguments, symbol)| {
                (
                    ty,
                    mojito_types::ct::FuncSymbolRef {
                        symbol: SymbolRef::new(symbol),
                        arguments,
                    },
                )
            })
        })
    }

    /// The rejection of an application or subscript headed by `name` that
    /// reads no compile-time value: an unknown type when `name` names no
    /// declaration in scope, as upstream rejects the use of an unknown
    /// declaration.
    fn unresolved_head(&self, name: &str) -> TypeError {
        if self.declares(name) {
            TypeError::NotComptime(name.to_string())
        } else {
            TypeError::UnknownType(name.to_string())
        }
    }

    /// [`Self::build_ct`] for a shape no direct arm reads: a `TypeList`
    /// read, a reflection query (`reflect[T].field_count()`, a constant for
    /// a struct subject and a query node for a symbolic one), or a
    /// positioned application, else the shape's rejection.
    fn build_ct_rest(&self, expr: &Expr, recording: Recording) -> Result<ParamExpr, TypeError> {
        // A pack spread in the type context (`*args: *Ts`) is the pack it
        // names while that pack is still a parameter.
        if matches!(expr.kind, ExprKind::Spread(_))
            && let Some(pack) = self.pack_spread_argument(&ParamArg::Value(expr.clone()))
        {
            return Ok(self.param_context.type_shape(pack?));
        }
        if let Some(folded) = self.folded_builtin_application(expr) {
            return Ok(folded);
        }
        // A scalar's storage: `n._mlir_value`, `Int(mlir_value=s)`, and the
        // `__mlir_op` arithmetic over it.
        if let Some(storage) = self.scalar_storage_expression(expr, recording) {
            return storage;
        }
        if let ExprKind::Call {
            name,
            param_args,
            args,
            kwargs,
        } = &expr.kind
            && param_args.is_empty()
            && kwargs.is_empty()
        {
            match (name.as_str(), args.as_slice()) {
                // `conforms_to(Ts.values, Trait)`: the pack's conformance
                // query.
                ("conforms_to", [subject, _]) if pack_values_projection(subject).is_some() => {
                    return self
                        .compile_generic_constraint(expr)
                        .and_then(|constraint| self.pack_proposition_value(&constraint));
                }
                ("conforms_to", [subject, traits]) => {
                    return self.conformance_query(subject, traits);
                }
                ("type_of", [operand]) => {
                    return Ok(self
                        .param_context
                        .type_shape(self.type_of_operand(operand)?));
                }
                ("conforms_to" | "type_of", _) => {
                    return Err(TypeError::ArityMismatch {
                        name: name.clone(),
                        expected: if name == "type_of" { 1 } else { 2 },
                        got: args.len(),
                    });
                }
                _ => {}
            }
        }
        // An element or the length of a `TypeList` value (`r[0]`,
        // `Self.Ts.reverse()[0]`, `TypeList[Ts.values]().length`).
        if let Some(read) = self.type_list_read(expr, recording) {
            return read;
        }
        // A compile-time struct value's subscript is its `__getitem_param__`
        // member's application, as upstream's `SubscriptNode` over a value
        // is, or its getter method's ([`Self::positioned_application`]).
        if let ExprKind::Index { object, index } = &expr.kind
            && let Some(value_ty) = self.compile_time_struct_value(object)
        {
            let value_ty = value_ty?;
            if let Some(ty) = self.parameterized_assoc_application(
                &value_ty,
                "__getitem_param__",
                &[mojito_ast::ast::ParamArg::Value(index.as_ref().clone())],
            )? {
                return Ok(self.param_context.type_shape(ty));
            }
            // A getter method's subscript is its application.
            return self
                .positioned_application(expr)
                .ok_or_else(|| TypeError::NotIndexable(value_ty.to_string()));
        }
        if let Some(value) = self.eval_reflection_expr(expr)? {
            return self.expr_param(&value);
        }
        // A reflected field handle's `.T` (`reflect[P].field_at[1].T`,
        // `s.field["x"].T`, `f.T` over a bound handle) is the field's type.
        if matches!(&expr.kind, ExprKind::Member { field, .. } if field == "T")
            && let Some(reflected) = self.reflected_type_operand(expr)?
        {
            return Ok(self.param_context.type_shape(reflected));
        }
        // A type's type member (`Meta.KGENTypeType`, `S[Int].Of[Bool]`) is
        // the type it names.
        if let ExprKind::Member { object, field } = &expr.kind
            && spells_member_base(object)
            && let Ok(ty) = self.member_type(object, field, &[])
        {
            return Ok(self.param_context.type_shape(ty));
        }
        if let ExprKind::Member { object, field } = &expr.kind {
            if matches!(&object.kind, ExprKind::Identifier(name) if name == LangItem::DType.linked())
            {
                return Err(TypeError::Unsupported(format!(
                    "unknown DType member '{field}'"
                )));
            }
            // A type application whose own resolution fails reports
            // why (`Box[Self.B].w` over a type member `B`).
            if !matches!(&object.kind, ExprKind::Identifier(_))
                && let Some(Err(error)) = self.member_type_operand_resolution(object)
            {
                return Err(error);
            }
        }
        // A `TypeList` proposition (`Ts.all_conforms_to[T]()`,
        // `TypeList[Ts.values]().contains[T]()`, `tl.all[P]()`): a pack's
        // query, or a closed list's answer.
        if let Ok(Some(proposition)) = self.compile_typelist_proposition(expr) {
            return self.pack_proposition_value(&proposition);
        }
        if let Some(applied) = self.positioned_application(expr) {
            return Ok(applied);
        }
        // A subscript of a member that names no compile-time value is an
        // indexed projection: a parameterized member's application
        // (`Self.IteratorType[origin_of(self)]`, `C.IteratorType[o]`) or an
        // index into a dependent type sequence (`values.Ts[i]`). A
        // selection on a bound reflection handle (`s.field_at[0]`) is the
        // handle value the reflection reader owns.
        if let Some((object, index)) = member_subscript(expr)
            && !super::reflection::spells_reflection_handle(expr)
            && !matches!(self.reflection_handle(expr), Ok(Some(_)))
        {
            return Ok(self
                .param_context
                .type_shape(self.indexed_projection_type(object, index)?));
        }
        Err(self.ct_expression_rejection(expr))
    }

    /// Why the compile-time expression `expr`, which no parameter
    /// expression arm claims, is rejected. Explaining the rejection records
    /// nothing: the selections and typings it makes lift no operand.
    fn ct_expression_rejection(&self, expr: &Expr) -> TypeError {
        if self.probing_literal.get() {
            return TypeError::NotComptime("not an exact literal".to_string());
        }
        self.probe(|| self.explained_rejection(expr))
    }

    /// [`Self::ct_expression_rejection`]'s explanation.
    fn explained_rejection(&self, expr: &Expr) -> TypeError {
        match (self.calls_raising_application(expr), &expr.kind) {
            (Some(function), _) => TypeError::BadCall {
                func: function.to_string(),
                reason: "cannot call raising function in type parameter".to_string(),
            },
            (None, ExprKind::Member { .. }) if let Some(found) = self.raw_origin_read(expr) => {
                raw_origin_value_unsupported(&found)
            }
            (None, ExprKind::Member { object, field }) => self
                .undeclared_struct_member(object, field)
                .unwrap_or_else(|| {
                    TypeError::NotComptime(
                        "unsupported associated comptime member access".to_string(),
                    )
                }),
            (None, ExprKind::Index { object, .. } | ExprKind::MultiIndex { object, .. })
                if let ExprKind::Identifier(name) = &object.kind =>
            {
                self.unresolved_head(name)
            }
            (None, _) => self.run_time_call_rejection(expr).unwrap_or_else(|| {
                TypeError::NotComptime("not an associated comptime expression".to_string())
            }),
        }
    }

    /// The type a function-type or `__generator_type` operand spells
    /// ([`Self::callable_type`]), recorded at it when `recording` records.
    fn callable_type_operand(&self, expr: &Expr, recording: Recording) -> Result<Ty, TypeError> {
        let ty = self.callable_type(expr)?;
        if recording == Recording::Record {
            self.record_at(expr.source_span()).type_operand = Some(self.type_handle(&ty)?);
        }
        Ok(ty)
    }

    /// The type member `Self.field` reads once no parameter or shell
    /// member of `Self` has the name: a trait's associated type
    /// (`Self.Element`) or a concrete `Self`'s declared member. A field of
    /// the instance is no member of the type.
    fn self_type_member(&self, field: &str) -> Result<Ty, TypeError> {
        if let Some(error) = self.instance_field_without_instance(field) {
            return Err(error);
        }
        self.associated_type_for_self(field)
    }

    /// The type member `field` read through `object`, a type (`T.Element`
    /// over an `Iterator`-bound `T`, `D.Y` over a generator). `None` when
    /// `object` is a pack, whose members are its list's (`Self.Ts.length`),
    /// or is no type, or when the type has no type member `field`, which
    /// the value reads build.
    fn member_through_type(&self, object: &Expr, field: &str) -> Option<Ty> {
        self.member_read_through_type(object, field)?.ok()
    }

    /// [`Self::member_through_type`]'s read, its failure included: `None`
    /// when `object` is a pack or no type.
    fn member_read_through_type(
        &self,
        object: &Expr,
        field: &str,
    ) -> Option<Result<Ty, TypeError>> {
        if self.type_pack_named(object).is_some()
            || self.value_pack_named(object).is_some()
            || !self.denotes_type_value(object)
        {
            return None;
        }
        (!object.is_sentinel()).then(|| self.member_type(object, field, &[]))
    }

    /// Why `expr`, read where only a type is accepted, is no type when it
    /// reads a member through a type that declares no type member of its
    /// name (`C.size` over a bound declaring `comptime size: Int`, `M.Y`
    /// over a struct with no member `Y`). `None` for any other expression.
    fn missing_type_member(&self, expr: &Expr) -> Option<TypeError> {
        let ExprKind::Member { object, field } = &expr.kind else {
            return None;
        };
        self.member_read_through_type(object, field)?.err()
    }

    /// The type an alias application that builds to no type denotes in
    /// the type context: a type alias applied with holes
    /// (`ImmPointer[Int, _]`, whose value is the type generator over its
    /// open slot) is the application with each hole left to inference,
    /// and a predicate alias (`IsCopy[Int]`) is a proposition, which the
    /// alias application rejects as no type. `None` for any other
    /// expression.
    fn holed_alias_type(&self, expr: &Expr) -> Result<Option<Ty>, TypeError> {
        let Some((name, args)) = self.parameter_application(expr) else {
            return Ok(None);
        };
        if self.binds(name)
            || !self.comptime_aliases.get(name).is_some_and(|alias| {
                matches!(alias.body, AliasBody::Type(_) | AliasBody::Predicate(_))
            })
        {
            return Ok(None);
        }
        Ok(match self.applied_type_value(name, &args)? {
            Some((CtValue::Type(ty), _)) => Some(ty),
            _ => None,
        })
    }

    /// What `expr` builds to under the scopes open: `Some` type, or `None`
    /// when it builds to a value. Builds silently, inside an evaluation: the
    /// caller records once the type is accepted. A value that reads a type's
    /// member the type lacks, or an alias left holed, answers as
    /// [`Self::denoted_type`] reports it.
    fn denotation(&self, expr: &Expr) -> Result<Option<TableType>, TypeError> {
        Ok(self.typed_denotation(expr)?.map(|(ty, _)| ty))
    }

    /// [`Self::denotation`] with the built type's meta-type.
    fn typed_denotation(&self, expr: &Expr) -> Result<Option<(TableType, MetaTy)>, TypeError> {
        let built = self
            .evaluating(|| self.build_ct(expr, Recording::Silent))
            .map_err(|error| self.missing_type_member(expr).unwrap_or(error))?;
        if built.meta().is_type() {
            let ty = self.table_type(mojito_types::types::DependentType::resolve(built.clone()))?;
            // A shape over a residual selection (a local alias of one) is
            // typed as the selection is.
            let meta = ty
                .handle()
                .expression(self.ctx)
                .and_then(|selection| self.seam.param(selection).ok())
                .filter(|selection| selection.meta().is_type())
                .unwrap_or(built)
                .meta()
                .clone();
            return Ok(Some((ty, meta)));
        }
        if let Some(ty) = self.holed_alias_type(expr)? {
            return Ok(Some((self.table_type(ty)?, MetaTy::Type)));
        }
        self.missing_type_member(expr).map_or(Ok(None), Err)
    }

    /// A parameterized declaration's body as a type template
    /// ([`Self::body_type`]), or [`MemberBodyError::NotAType`] when it
    /// evaluates to a value.
    fn body_template(&self, body: &Expr) -> Result<TableType, MemberBodyError> {
        match self.body_type(body) {
            Ok(Some(template)) => Ok(template),
            Ok(None) => Err(MemberBodyError::NotAType),
            Err(error) => Err(MemberBodyError::Failed(error)),
        }
    }

    /// The type a declaration's body evaluates to under its binders, or
    /// `None` when it evaluates to a value, as upstream emits the body and
    /// keeps a type result. Unlike an annotation's ([`Self::annotation_type`]),
    /// a body the builder cannot read for a declared name keeps the
    /// builder's failure: a value binder is no runtime variable.
    fn body_type(&self, body: &Expr) -> Result<Option<TableType>, TypeError> {
        self.at_annotation_depth(body, || {
            self.denotation(body)
                .map_err(|error| match self.annotation_failure(body, error) {
                    AnnotationFailure::Reported(error) => error,
                    AnnotationFailure::Unread(unbound) => TypeError::NotComptime(unbound),
                })
        })
    }

    /// How a type expression's build failure reads. A name chain whose
    /// head names nothing (`Undeclared`, `Undeclared[Int]`,
    /// `Undeclared.Inner`) is an unknown type; a head that names a
    /// declaration keeps the builder's own failure; a name the expression
    /// reads that names nothing (`Int if n > 0 else Undeclared`) is the
    /// unknown declaration upstream's name lookup reports while emitting
    /// it; any other unread name is left to the caller.
    fn annotation_failure(&self, expr: &Expr, error: TypeError) -> AnnotationFailure {
        let TypeError::NotComptime(unbound) = error else {
            return AnnotationFailure::Reported(error);
        };
        // A reflected handle's `.T` over a selection that does not resolve
        // (`r.T` over `reflect[P].field["missing"]`) reports the selection.
        if let Err(selection) = self.reflected_type_operand(expr) {
            return AnnotationFailure::Reported(selection);
        }
        AnnotationFailure::Reported(match annotation_head(expr) {
            Some(head)
                if head == unbound
                    || matches!(self.build_ct_name(head, Recording::Silent),
                        Err(TypeError::UnknownType(name) | TypeError::NotComptime(name))
                            if name == head) =>
            {
                TypeError::UnknownType(head.to_string())
            }
            Some(head) if self.declares(head) => TypeError::NotComptime(unbound),
            _ if !self.declares(&unbound)
                && super::comptime_validation::names_read(expr).contains(&unbound) =>
            {
                TypeError::UndefinedVariable(unbound)
            }
            _ => return AnnotationFailure::Unread(unbound),
        })
    }

    /// The rejection of `object.field` over a declared struct that has no
    /// member `field` yet: before the struct's members register (a trait's
    /// signature reading one) it is the read a deferred declaration waits
    /// on, and after it the member is missing. `None` when `object` names
    /// no struct or the struct's member `field` has registered.
    fn undeclared_struct_member(&self, object: &Expr, field: &str) -> Option<TypeError> {
        let subject = self.member_subject(object)?;
        let applied = self.nominal_struct(self.asked(&subject))?;
        (!self
            .structs
            .get(applied.symbol.as_str())?
            .registered_member(field))
        .then(|| TypeError::NoTypeAttribute {
            type_name: subject.to_string(),
            attribute: field.to_string(),
        })
    }

    /// `IsTrivially{Movable,Copyable,Deinitable}[T]` read as a `Bool`
    /// value: `True` where the type is trivial now, the proposition over a
    /// type the instance closes, and `False` for any other closed type.
    /// `None` for any other expression.
    fn trivial_predicate_value(&self, expr: &Expr) -> Option<Result<ParamExpr, TypeError>> {
        let (name, args) = expr.bracket_application()?;
        let kind =
            mojito_types::types::trivial_predicate_name(name).filter(|_| !self.binds(name))?;
        let subject = match &*args {
            [mojito_ast::ast::ParamArg::Value(value)] => self.comptime_type_operand(value),
            _ => Err(TypeError::Unsupported(format!(
                "{name}[T] takes exactly one type argument"
            ))),
        };
        let context = &self.param_context;
        Some(subject.and_then(|ty| {
            let ty = ty.ok_or_else(|| {
                TypeError::NotComptime(format!("{name}[T] takes a type argument"))
            })?;
            if self.is_trivially(kind, self.asked(&ty)) {
                return Ok(context.boolean(true));
            }
            self.conformance_subject(self.asked(&ty)).map_or_else(
                || Ok(context.boolean(false)),
                |subject| context.trivial(kind, &subject).map_err(param_error),
            )
        }))
    }

    /// The `Bool` value of a pack or `TypeList` proposition the constraint
    /// compiler read: a closed list's answer, else the pack's query, which
    /// the elaborator answers per instance.
    pub(super) fn pack_proposition_value(
        &self,
        proposition: &GenericConstraint,
    ) -> Result<ParamExpr, TypeError> {
        use mojito_types::param_expr::PackQuery;
        let context = &self.param_context;
        let unsupported =
            || TypeError::Unsupported("a pack proposition over no pack parameter".to_string());
        let pack = |operand: &ConstraintOperand| match operand {
            ConstraintOperand::Param(pack) => Ok(self.type_pack_reference(pack, &[], None)),
            _ => Err(unsupported()),
        };
        Ok(match proposition {
            GenericConstraint::Bool(value) => context.boolean(*value),
            GenericConstraint::And(left, right) => context
                .infix(
                    InfixOp::And,
                    &self.pack_proposition_value(left)?,
                    &self.pack_proposition_value(right)?,
                )
                .map_err(param_error)?,
            GenericConstraint::Conforms {
                operand: ConstraintOperand::Values(list),
                trait_name,
            } => context.pack_query(&pack(list)?, PackQuery::Conforms(trait_name.clone())),
            GenericConstraint::PackPredicate {
                operand,
                predicate,
                all,
            } => context.pack_query(
                &pack(operand)?,
                PackQuery::Predicate {
                    predicate: predicate.clone(),
                    all: *all,
                },
            ),
            GenericConstraint::PackContains { operand, element } => {
                let element = match element {
                    ConstraintOperand::Type(ty) => ty.clone(),
                    ConstraintOperand::Param(binder) => {
                        self.binder_type(binder).ok_or_else(unsupported)?
                    }
                    _ => return Err(unsupported()),
                };
                context.pack_query(
                    &pack(operand)?,
                    PackQuery::Contains(context.type_shape(element)),
                )
            }
            _ => return Err(unsupported()),
        })
    }

    /// An element (`r[0]`, `Self.Ts.reverse()[0]`) or the length
    /// (`TypeList[Ts.values]().length`) of a `TypeList` value. `None` when `expr` reads no `TypeList` value.
    fn type_list_read(
        &self,
        expr: &Expr,
        recording: Recording,
    ) -> Option<Result<ParamExpr, TypeError>> {
        let receiver = |object: &Expr| self.typelist_receiver(object).transpose();
        match &expr.kind {
            ExprKind::Index { object, index } => {
                let receiver = match self.typed_typelist_receiver(object).transpose()? {
                    Ok((TypeListReceiver::Pack(_), _)) => return None,
                    receiver => receiver,
                };
                Some(receiver.and_then(|(receiver, element)| {
                    let list = self.receiver_list(receiver)?;
                    let _lifting = self.lifting_position();
                    let index =
                        self.build_ct(index, recording)
                            .map_err(|_| TypeError::TypeMismatch {
                                expected: "a compile-time Int index".to_string(),
                                found: "a runtime value".to_string(),
                                context: "TypeList index".to_string(),
                            })?;
                    // The index binds `__getitem_param__[idx: Int]`'s
                    // parameter, so a literal is materialized as `Int`.
                    let index = match index.as_constant() {
                        Some(literal @ CtValue::IntLiteral(_)) => literal
                            .clone()
                            .materialize_as(&Ty::int())
                            .map_or(Ok(index), |int| self.ct_param(int))?,
                        _ => index,
                    };
                    self.param_context
                        .list_get_as(&list, &index, Some(&element))
                        .map_err(param_error)
                }))
            }
            // A value pack's `length` is its `ParameterList`'s declared member,
            // which the ordinary member read answers.
            ExprKind::Member { object, field } if field == "length" => match receiver(object)? {
                Ok(TypeListReceiver::Pack(pack)) if self.pack_reference(&pack.name).is_none() => {
                    None
                }
                receiver => Some(receiver.and_then(|receiver| self.type_list_length(receiver))),
            },
            _ => None,
        }
    }

    /// The type of the compile-time struct value `expr` denotes: a
    /// construction ([`Self::compile_time_value_type`]), or a name bound to
    /// one or to any compile-time value of a struct type. `None` for any
    /// other expression.
    fn compile_time_struct_value(&self, expr: &Expr) -> Option<Result<Ty, TypeError>> {
        match &expr.kind {
            ExprKind::Identifier(name) => match self.local_comptime_value(name) {
                Some(bound) => self.compile_time_struct_value(bound),
                None => self
                    .build_ct_name(name, Recording::Silent)
                    .ok()?
                    .meta()
                    .as_value()
                    .filter(|ty| self.asked(ty).non_pointer_struct(self.ctx).is_some())
                    .cloned()
                    .map(Ok),
            },
            ExprKind::Call { name, .. }
                if self.structs.contains_key(name) || self.comptime_aliases.contains_key(name) =>
            {
                Some(self.compile_time_value_type(expr))
            }
            ExprKind::Invoke { .. } => Some(self.compile_time_value_type(expr)),
            _ => None,
        }
    }

    /// The length of a `TypeList` value.
    fn type_list_length(&self, receiver: TypeListReceiver) -> Result<ParamExpr, TypeError> {
        let list = self.receiver_list(receiver)?;
        self.param_context.list_length(&list).map_err(param_error)
    }

    /// Whether `expr` is spelled as something that may denote a type: a
    /// name, an application, a type value, a member or subscript rooted at a
    /// name, none of them a runtime binding, or a conditional over two such
    /// arms (`Int if c else String`).
    pub(super) fn may_denote_type(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Identifier(name) => !self.binds(name),
            _ if expr.is_type_expression() => true,
            ExprKind::Call { name, .. } => name == "type_of",
            ExprKind::IfExpr {
                then_branch,
                else_branch,
                ..
            } => self.may_denote_type(then_branch) && self.may_denote_type(else_branch),
            ExprKind::Member { object, .. }
            | ExprKind::Index { object, .. }
            | ExprKind::MultiIndex { object, .. } => self.may_denote_type(object),
            _ => false,
        }
    }

    /// `conforms_to(subject, Tr)`, upstream's compile-time conformance
    /// query, as a `Bool` parameter expression: a closed type's answer, or
    /// the conjunction of `Conforms` propositions over a type the instance
    /// closes, which `native::mono` decides.
    pub(super) fn conformance_query(
        &self,
        subject: &Expr,
        traits: &Expr,
    ) -> Result<ParamExpr, TypeError> {
        let trait_names = self.conformance_traits(traits).ok_or_else(|| {
            TypeError::Unsupported(
                "conforms_to takes a trait name, or a '&' conjunction of trait names, as its \
                 second argument"
                    .to_string(),
            )
        })??;
        // A subject naming no declaration is the read's own failure, as
        // upstream reports an unknown declaration.
        let operand = self
            .comptime_type_operand(subject)?
            .ok_or_else(|| match &subject.kind {
                ExprKind::Identifier(name) if !self.declares(name) => {
                    TypeError::NotComptime(name.clone())
                }
                _ => TypeError::NotComptime(
                    "conforms_to takes a type as its first argument".to_string(),
                ),
            })?;
        let context = &self.param_context;
        let operand = self.asked(&operand);
        let Some(subject) = self.conformance_subject(operand) else {
            let conforms = !operand.reflects_no_conformance(self.ctx)
                && trait_names
                    .iter()
                    .all(|trait_name| self.conforms_to(operand, trait_name));
            return self.ct_param(CtValue::Bool(conforms));
        };
        let mut propositions = trait_names
            .iter()
            .map(|trait_name| context.conforms(&subject, trait_name).map_err(param_error));
        let first = propositions.next().ok_or_else(|| {
            TypeError::Unsupported("conforms_to takes at least one trait".to_string())
        })??;
        propositions.try_fold(first, |all, proposition| {
            context
                .infix(InfixOp::And, &all, &proposition?)
                .map_err(param_error)
        })
    }

    /// The subject of a `conforms_to` proposition over `ty`: a dependent
    /// type's expression or an open type's shape. `None` for a closed type,
    /// whose conformance is decided now.
    pub(super) fn conformance_subject(&self, ty: AstType) -> Option<ParamExpr> {
        if let Some(expression) = ty.expression(self.ctx) {
            return self.seam.param(expression).ok();
        }
        ty.is_symbolic(self.ctx)
            .then(|| self.held_type(ty).ok())
            .flatten()
            .map(|ty| self.param_context.type_shape(ty))
    }

    /// The parameter expression a value argument's node `expr` denotes: a
    /// residual as it is, a closed value as [`Self::ct_param`] builds it.
    pub(super) fn expr_param(&self, expr: &ParamExpr) -> Result<ParamExpr, TypeError> {
        match expr.as_constant() {
            Some(value) => self.ct_param(value.clone()),
            None => Ok(expr.clone()),
        }
    }

    /// `value` as a parameter expression: a type as its shape, closed or
    /// not, and any other value as its constant.
    fn ct_param(&self, value: CtValue) -> Result<ParamExpr, TypeError> {
        match value {
            CtValue::Type(ty) => Ok(self.param_context.type_shape(ty)),
            value => self.param_context.constant(value).map_err(param_error),
        }
    }

    /// The KGEN type `` __mlir_type.`name` `` names, or the attribute
    /// `` __mlir_attr.`text` ``: an untyped one upstream's `!kgen.deferred`
    /// constant, a typed one a constant of its type. `None` for any other
    /// member.
    fn mlir_member(&self, object: &Expr, field: &str) -> Option<Result<ParamExpr, TypeError>> {
        let ExprKind::Identifier(base) = &object.kind else {
            return None;
        };
        match base.as_str() {
            "__mlir_type" if !self.binds(base) => Some(
                mojito_types::types::mlir_type_named(field)
                    .map(|ty| self.param_context.type_shape(ty))
                    .ok_or_else(super::type_resolution::unsupported_mlir_type),
            ),
            "__mlir_attr" => Some(
                super::comptime_validation::mlir_attribute_expr(
                    &self.param_context,
                    &self.seam,
                    field,
                )
                .map(|(value, _)| value),
            ),
            _ => None,
        }
    }

    /// The attribute a bracketed `__mlir_attr[…]` spells, its text pieces
    /// concatenated with each operand spliced in, as KGEN reads it. With no
    /// operand it is the attribute the dotted form spells
    /// ([`super::comptime_validation::mlir_attribute`]). With operands, a
    /// `#kgen.param_list.size` of a raw list is its length as an `index`,
    /// a `#kgen.param_list.get` the list's element at an `index`, and a
    /// `#pop.variadic_to_array` its values as a `!pop.array`; any other
    /// attribute with operands is outside the subset.
    fn mlir_bracket_attribute(
        &self,
        args: &[ParamArg],
        recording: Recording,
    ) -> Result<ParamExpr, TypeError> {
        let (text, operands) = mojito_types::types::mlir_attribute_spelling(args);
        if operands.is_empty() {
            return super::comptime_validation::mlir_attribute_expr(
                &self.param_context,
                &self.seam,
                &text,
            )
            .map(|(value, _)| value);
        }
        let context = &self.param_context;
        let shape: String = text.split_whitespace().collect();
        match (shape.as_str(), operands.as_slice()) {
            ("#kgen.param_list.size<:{}{}>:index", [list_type, list]) => {
                let list = self.bracket_raw_list(list_type, list, recording)?;
                context
                    .list_length(&list)
                    .and_then(|length| context.cast_to_builtin(&length))
                    .map_err(param_error)
            }
            // A raw list of values as the `!pop.array` of them
            // (`ParameterList.get_span`'s constant).
            ("#pop.variadic_to_array<:{}{}>", [list_type, list]) => {
                let list = self.bracket_raw_list(list_type, list, recording)?;
                let element = match list.meta() {
                    MetaTy::ParamList(element) => element.as_value().cloned(),
                    _ => None,
                }
                .ok_or_else(|| TypeError::TypeMismatch {
                    expected: "a parameter list of values".to_string(),
                    found: list.meta().to_string(),
                    context: "the list operand of '#pop.variadic_to_array'".to_string(),
                })?;
                context
                    .variadic_to_array(&element, &list)
                    .map_err(param_error)
            }
            ("#kgen.param_list.get<:{}{},{}>:{}", [list_type, list, index, element]) => {
                let list = self.bracket_raw_list(list_type, list, recording)?;
                let index = self.bracket_operand(index, recording)?;
                if !self.is_value_of::<IndexType>(&index) {
                    return Err(TypeError::TypeMismatch {
                        expected: "an 'index' value".to_string(),
                        found: index.meta().to_string(),
                        context: "the index of '#kgen.param_list.get'".to_string(),
                    });
                }
                let element = mojito_types::types::DependentType::resolve(
                    self.bracket_operand(element, recording)?,
                );
                // The result is typed by a closed `: +Trait` operand, so a
                // selected type meets that trait and nothing beyond it. A
                // trait still a binder (`+Self.Trait` inside `TypeList`,
                // which every pack element applies) types the element by its
                // pack's declaration instead, read by `opaque_element`.
                let selected = self
                    .asked(&element)
                    .isa::<TraitType>(self.ctx)
                    .then(|| MetaTy::trait_typed(element.clone()))
                    .flatten();
                let element = MetaTy::value(element);
                if list.meta().erased() != MetaTy::ParamList(Box::new(element.erased())) {
                    return Err(TypeError::TypeMismatch {
                        expected: format!("an element of {}", list.meta()),
                        found: element.to_string(),
                        context: "the result type of '#kgen.param_list.get'".to_string(),
                    });
                }
                context
                    .int_of_index(&index)
                    .and_then(|index| context.list_get_as(&list, &index, selected.as_ref()))
                    .map_err(param_error)
            }
            ("#kgen.param.expr<data_to_str,{},{}>:!kgen.string", [string, rest]) => {
                let string = self.bracket_operand(string, recording)?;
                let is_view = |meta: &MetaTy| {
                    meta.as_value().is_some_and(|ty| {
                        self.asked(ty)
                            .dyn_cast::<StructType>(self.ctx)
                            .is_some_and(|view| {
                                mojito_types::types::is_stdlib_string_span_struct(&view.symbol)
                            })
                    })
                };
                if !is_view(string.meta()) {
                    return Err(TypeError::TypeMismatch {
                        expected: "a 'StringSpan' value".to_string(),
                        found: string.meta().to_string(),
                        context: "the string operand of '#kgen.param.expr<data_to_str>'"
                            .to_string(),
                    });
                }
                let rest = self.bracket_operand(rest, recording)?;
                if !matches!(rest.meta(), MetaTy::ParamList(element) if is_view(element)) {
                    return Err(TypeError::TypeMismatch {
                        expected: "a parameter list of 'StringSpan' values".to_string(),
                        found: rest.meta().to_string(),
                        context: "the list operand of '#kgen.param.expr<data_to_str>'".to_string(),
                    });
                }
                context
                    .op(ParamOp::DataToStr, &[string, rest])
                    .map_err(param_error)
            }
            ("#kgen.param.expr<target_has_feature,{},{}>:i1", [target, name]) => {
                let target = self.bracket_target(target, recording)?;
                let name = self.bracket_operand(name, recording)?;
                if !self.is_value_of::<StringType>(&name) {
                    return Err(TypeError::TypeMismatch {
                        expected: "a '!kgen.string' value".to_string(),
                        found: name.meta().to_string(),
                        context: "the feature operand of '#kgen.param.expr<target_has_feature>'"
                            .to_string(),
                    });
                }
                context
                    .op(ParamOp::TargetHasFeature, &[target, name])
                    .map_err(param_error)
            }
            // A compile-time define (`mojo -D name=value`): whether it is
            // defined, or its value as a string or an `index`.
            (shape, [name])
                if let Some(result) = shape
                    .strip_prefix("#kgen.param.expr<get_env,{}>:")
                    .and_then(|result| self.get_env_result(result)) =>
            {
                let name = self.bracket_operand(name, recording)?;
                if !self.is_value_of::<StringType>(&name) {
                    return Err(TypeError::TypeMismatch {
                        expected: "a '!kgen.string' value".to_string(),
                        found: name.meta().to_string(),
                        context: "the name operand of '#kgen.param.expr<get_env>'".to_string(),
                    });
                }
                context
                    .op(ParamOp::GetEnv, &[context.type_shape(result), name])
                    .map_err(param_error)
            }
            (shape, [target]) if let Some(field) = target_field_read(shape) => {
                let target = self.bracket_target(target, recording)?;
                let name = context
                    .constant(CtValue::KgenString(field.to_string()))
                    .map_err(param_error)?;
                context
                    .op(ParamOp::TargetGetField, &[target, name])
                    .map_err(param_error)
            }
            // KGEN's `rebind` changes only the static type of a type
            // parameter, from its trait to `!kgen.type`.
            ("#kgen.param.expr<rebind,#kgen.type<!kgen.param<{}>>:{}>:!kgen.type", [ty, bound]) => {
                if !matches!(
                    self.trait_type_arg(bound),
                    Some(Ok(bound)) if self.asked(&bound).isa::<TraitType>(self.ctx)
                ) {
                    return Err(TypeError::TypeMismatch {
                        expected: "a trait".to_string(),
                        found: format!("{bound:?}"),
                        context: "the trait operand of '#kgen.param.expr<rebind>'".to_string(),
                    });
                }
                self.bracket_type_operand(ty, recording)
            }
            // KGEN's pointer maps over a list of types: `variadic_ptr_map`
            // at an address space (`0: index`, the default `!kgen.pointer`'s)
            // gives the pointers to them, and `variadic_ptrremove_map` the
            // pointees of a list of pointers.
            (shape, [list, result])
                if let Some(space) = shape
                    .strip_prefix("#kgen.param.expr<variadic_ptr_map,{},")
                    .and_then(|rest| rest.strip_suffix(":index>:{}"))
                    .and_then(|space| space.parse().ok()) =>
            {
                let list = self.bracket_type_list(list, result, "variadic_ptr_map", recording)?;
                context
                    .list_pointer_map(&list, mojito_types::types::AddressSpaceSlot::Known(space))
                    .map_err(param_error)
            }
            ("#kgen.param.expr<variadic_ptrremove_map,{}>:{}", [list, result]) => {
                let list =
                    self.bracket_type_list(list, result, "variadic_ptrremove_map", recording)?;
                context.list_pointer_remove(&list).map_err(param_error)
            }
            (shape, [ty, target])
                if let Some(query) = shape
                    .strip_prefix("#kgen.param.expr<")
                    .and_then(|rest| rest.strip_suffix(",#kgen.type<{}>:!kgen.type,{}>:index"))
                    .and_then(|name| {
                        mojito_types::param_expr::LayoutQuery::of_function(&format!("kgen.{name}"))
                    }) =>
            {
                let ty = self.bracket_type_operand(ty, recording)?;
                let target = self.bracket_target(target, recording)?;
                Ok(context.layout_query(query, &ty, &target))
            }
            // Whole-value identity of two parameters of one type, a
            // `Bool` (`StringLiteral._is_identical`).
            ("#kgen.param.identical<{},{}>:!kgen.scalar<bool>", [left, right]) => {
                let left = self.bracket_operand(left, recording)?;
                let right = self.bracket_operand(right, recording)?;
                if left.meta().erased() != right.meta().erased() {
                    return Err(TypeError::TypeMismatch {
                        expected: left.meta().to_string(),
                        found: right.meta().to_string(),
                        context: "the operands of '#kgen.param.identical'".to_string(),
                    });
                }
                Ok(context.identical(&left, &right))
            }
            // Two `!kgen.string`s' texts, concatenated
            // (`StringLiteral.__add__`).
            ("#pop.string_concat<{},{}>:!kgen.string", [left, right]) => {
                let left = self.bracket_operand(left, recording)?;
                let right = self.bracket_operand(right, recording)?;
                if let Some(operand) = [&left, &right]
                    .into_iter()
                    .find(|operand| !self.is_value_of::<StringType>(operand))
                {
                    return Err(TypeError::TypeMismatch {
                        expected: "a '!kgen.string' value".to_string(),
                        found: operand.meta().to_string(),
                        context: "the operands of '#pop.string_concat'".to_string(),
                    });
                }
                context
                    .op(ParamOp::StringConcat, &[left, right])
                    .map_err(param_error)
            }
            // An `IntLiteral`'s value as an `index`, wrapped
            // (`IntLiteral.__mlir_index__`).
            (
                "#kgen.cast_to_builtin<#pop.int_literal_convert<{}>:!kgen.scalar<index>>:index",
                [literal],
            ) => {
                let literal = self.bracket_operand(literal, recording)?;
                let storage = context.type_shape(mojito_types::types::storage_ty(&Ty::int()));
                context
                    .op(ParamOp::IntLiteralConvert, &[storage, literal])
                    .and_then(|storage| context.cast_to_builtin(&storage))
                    .map_err(param_error)
            }
            // A literal in every lane of a `SIMD`'s storage (upstream's
            // `SIMD.__init__(IntLiteral)` and `SIMD.__init__(FloatLiteral)`),
            // a value of that storage.
            (shape, [literal, ty]) if let Some(op) = literal_convert_op(shape) => {
                let storage = self
                    .lane_op_storage(ty)
                    .and_then(|storage| self.held_type(storage).ok())
                    .ok_or_else(|| TypeError::TypeMismatch {
                        expected: "a '!kgen.simd' type".to_string(),
                        found: format!("{ty:?}"),
                        context: format!("the result type of '{}'", op.name()),
                    })?;
                let literal = self.bracket_operand(literal, recording)?;
                context
                    .op(op, &[context.type_shape(storage), literal])
                    .map_err(param_error)
            }
            // A typed struct attribute: the value of the named struct type
            // whose fields its dictionary spells
            // (`#lit.struct<{_mlir_value = 0}> : SIMDLength`).
            (shape, [ty])
                if let Some(fields) = shape
                    .strip_prefix("#lit.struct<{")
                    .and_then(|rest| rest.strip_suffix("}>:{}")) =>
            {
                self.lit_struct_attribute(fields, ty, recording)
            }
            (shape, [literal]) if let Some(op) = literal_attribute_op(shape) => {
                let literal = self.bracket_operand(literal, recording)?;
                context.op(op, &[literal]).map_err(param_error)
            }
            // Upstream's literal operator dunders (`IntLiteral.__add__`,
            // `FloatLiteral.__lt__`): an arithmetic operator or a
            // comparison over two literal attributes of one kind.
            (shape, [left, right]) if let Some(op) = literal_binary_attribute_op(shape) => {
                let left = self.bracket_operand(left, recording)?;
                let right = self.bracket_operand(right, recording)?;
                context.infix(op, &left, &right).map_err(param_error)
            }
            _ => Err(TypeError::Unsupported(format!(
                "the attribute '__mlir_attr[`{text}`]' is outside the subset; only a closed \
                 attribute, '#kgen.param_list.size', '#kgen.param_list.get', \
                 '#kgen.param.expr<data_to_str>', '#kgen.param.expr<get_env>' at an 'i1', \
                 '!kgen.string', or 'index', '#kgen.param.expr<target_has_feature>', \
                 '#kgen.param.expr<target_get_field>' of a known field, \
                 '#kgen.param.expr<rebind>', '#kgen.param.expr<variadic_ptr_map>' at address \
                 space 0, '#kgen.param.expr<variadic_ptrremove_map>', \
                 '#kgen.param.expr<get_sizeof>', \
                 '#kgen.param.expr<get_alignof>', '#kgen.param.identical', \
                 '#pop.string_concat', '#pop.variadic_to_array', '#pop.int_literal_convert' and \
                 '#pop<float_literal_convert>' at a '!kgen.simd' type, \
                 '#pop<int_to_float_literal>', '#pop<float_to_int_literal>', \
                 '#pop<float_literal_isa>', '#pop<int_literal_bin>', \
                 '#pop<int_literal_cmp>', '#pop<float_literal_bin>', \
                 '#pop<float_literal_cmp>', and a '#lit.struct' of a struct type are read"
            ))),
        }
    }

    /// An operand of a bracketed `__mlir_attr[…]`, built as a compile-time
    /// expression, where a call is its application
    /// (`_get_kgen_string[name]()`). A `+` before it (`+Self.values`) is
    /// KGEN's splice of the operand into the attribute, not a `__pos__`
    /// call.
    fn bracket_operand(
        &self,
        operand: &ParamArg,
        recording: Recording,
    ) -> Result<ParamExpr, TypeError> {
        let _lifting = self.lifting_position();
        match operand {
            ParamArg::Value(Expr {
                kind: ExprKind::Prefix(PrefixOp::Pos, spliced),
                ..
            }) => self.build_ct(spliced, recording),
            ParamArg::Value(expr) => self.build_ct(expr, recording),
            ParamArg::Named { name, .. } => Err(TypeError::Unsupported(format!(
                "a keyword operand '{name}=' of a bracketed '__mlir_attr' is not supported"
            ))),
        }
    }

    /// The value a `#lit.struct<{field = value, …}> : T` attribute spells:
    /// a frozen value of the non-generic struct `T`, each declared field
    /// set once from an attribute KGEN parses at that type
    /// ([`lit_struct_field`]), as KGEN builds a `!lit.struct` constant. An
    /// entry naming no field is ignored, as at the pin.
    fn lit_struct_attribute(
        &self,
        fields: &str,
        ty: &ParamArg,
        recording: Recording,
    ) -> Result<ParamExpr, TypeError> {
        let ty = mojito_types::types::DependentType::resolve(self.bracket_operand(ty, recording)?);
        let Some((name, info)) = self
            .struct_application(self.asked(&ty))
            .filter(|(_, args)| args.is_empty())
            .and_then(|(name, _)| self.structs.get(&name).map(|info| (name, info)))
        else {
            return Err(TypeError::TypeMismatch {
                expected: "a non-generic struct type".to_string(),
                found: ty.to_string(),
                context: "the type of a '#lit.struct' attribute".to_string(),
            });
        };
        let mut spelled = split_attribute_list(fields)
            .into_iter()
            .map(|field| {
                field
                    .split_once('=')
                    .map(|(field, value)| (field.trim(), value.trim()))
                    .ok_or_else(|| TypeError::BadCall {
                        func: "__mlir_attr".to_string(),
                        reason: format!(
                            "invalid MLIR attribute: expected 'name = value' in the \
                             '#lit.struct' of '{name}', got '{field}'"
                        ),
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        // A struct whose typed fields have not arrived (a module alias
        // reads `SIMDLength` above the struct types) resolves its declared
        // annotations here, as the pin resolves a declaration on demand.
        let field_tys = if info.fields_resolved() {
            info.fields
                .iter()
                .map(|(field, ty)| (field.clone(), ty.clone()))
                .collect()
        } else {
            info.declared_field_names
                .iter()
                .cloned()
                .zip(&info.declared_field_types)
                .map(|(field, ty)| Ok((field, self.ty_from_anno(ty)?)))
                .collect::<Result<Vec<_>, _>>()?
        };
        let fields = field_tys
            .iter()
            .map(|(field, field_ty)| {
                let at = spelled
                    .iter()
                    .position(|(spelled, _)| spelled == field)
                    .ok_or_else(|| TypeError::BadCall {
                        func: "__mlir_attr".to_string(),
                        reason: format!(
                            "the '#lit.struct' of '{name}' does not set its field '{field}'"
                        ),
                    })?;
                let (_, value) = spelled.remove(at);
                self.lit_struct_field(value, field_ty, &format!("field '{field}' of '{name}'"))
                    .map(|value| (field.clone(), value))
            })
            .collect::<Result<Vec<_>, TypeError>>()?;
        self.param_context
            .constant(CtValue::Struct { name, fields })
            .map_err(param_error)
    }

    /// The `!kgen.type` operand of a `#kgen.param.expr<rebind>` or a layout
    /// read: a type expression (`Scalar[dtype]._mlir_type`), a type binder,
    /// or a local `comptime` bound to one, spliced or not.
    fn bracket_type_operand(
        &self,
        ty: &ParamArg,
        recording: Recording,
    ) -> Result<ParamExpr, TypeError> {
        let ty = self.bracket_operand(ty, recording)?;
        if !ty.meta().is_type() {
            return Err(TypeError::TypeMismatch {
                expected: "a type".to_string(),
                found: ty.meta().to_string(),
                context: "the '#kgen.type' operand of a '#kgen.param.expr' read".to_string(),
            });
        }
        Ok(ty)
    }

    /// The list of types a `#kgen.param.expr` pointer map reads, and the
    /// `KGENParamListType[!kgen.type]` result type it spells after it.
    fn bracket_type_list(
        &self,
        list: &ParamArg,
        result: &ParamArg,
        name: &str,
        recording: Recording,
    ) -> Result<ParamExpr, TypeError> {
        let list = self.bracket_operand(list, recording)?;
        let types = |meta: &MetaTy| matches!(meta, MetaTy::ParamList(element) if element.is_type());
        if !types(list.meta()) {
            return Err(TypeError::TypeMismatch {
                expected: "a parameter list of types".to_string(),
                found: list.meta().to_string(),
                context: format!("the list operand of '#kgen.param.expr<{name}>'"),
            });
        }
        let result = self.bracket_operand(result, recording)?;
        let result = MetaTy::value(mojito_types::types::DependentType::resolve(result));
        if !types(&result) {
            return Err(TypeError::TypeMismatch {
                expected: "'KGENParamListType[!kgen.type]'".to_string(),
                found: result.to_string(),
                context: format!("the result type of '#kgen.param.expr<{name}>'"),
            });
        }
        Ok(list)
    }

    /// The `!kgen.target` operand of a `#kgen.param.expr` read of a target.
    fn bracket_target(
        &self,
        target: &ParamArg,
        recording: Recording,
    ) -> Result<ParamExpr, TypeError> {
        let target = self.bracket_operand(target, recording)?;
        if !self.is_value_of::<TargetType>(&target) {
            return Err(TypeError::TypeMismatch {
                expected: "a '!kgen.target' value".to_string(),
                found: target.meta().to_string(),
                context: "the target operand of a '#kgen.param.expr' read".to_string(),
            });
        }
        Ok(target)
    }

    /// The raw parameter list a `#kgen.param_list` attribute reads, and the
    /// `KGENParamListType[T]` it spells before it, which must be the list's
    /// own type.
    fn bracket_raw_list(
        &self,
        list_type: &ParamArg,
        list: &ParamArg,
        recording: Recording,
    ) -> Result<ParamExpr, TypeError> {
        let list = self.bracket_operand(list, recording)?;
        if !matches!(list.meta(), MetaTy::ParamList(_)) {
            return Err(TypeError::TypeMismatch {
                expected: "a parameter list".to_string(),
                found: list.meta().to_string(),
                context: "the list operand of a '#kgen.param_list' attribute".to_string(),
            });
        }
        let list_type = self.bracket_operand(list_type, recording)?;
        let list_type = MetaTy::value(mojito_types::types::DependentType::resolve(list_type));
        if list_type != *list.meta() {
            return Err(TypeError::TypeMismatch {
                expected: list.meta().to_string(),
                found: list_type.to_string(),
                context: "the list type of a '#kgen.param_list' attribute".to_string(),
            });
        }
        Ok(list)
    }

    /// The parameter expression of an element or the length of a local
    /// display binding (`L[0]`, `len(L)`), which the elaborator evaluates:
    /// a query on the binding's sequence. `None` for any other expression.
    fn display_read(&self, expr: &Expr) -> Option<Result<ParamExpr, TypeError>> {
        match &expr.kind {
            ExprKind::Index { object, index } => {
                self.display_element(self.bound_display(object)?, index)
            }
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if super::builtins::names_len(name) && param_args.is_empty() && kwargs.is_empty() => {
                let [list] = args.as_slice() else {
                    return None;
                };
                Some(self.bound_display(list)?.length(&self.param_context))
            }
            _ => None,
        }
    }

    /// The parameter expression of element `index` of `display`, when a
    /// subscript reads it by position.
    fn display_element(
        &self,
        display: &super::comptime_validation::BoundDisplay,
        index: &Expr,
    ) -> Option<Result<ParamExpr, TypeError>> {
        match self.compile_dependent_ct_expr(index) {
            Ok(index) => display.element(&self.param_context, &index),
            Err(error) => Some(Err(error)),
        }
    }

    /// The projection of `field` out of `object` when `object` compiles to a
    /// struct-typed parameter value declaring that field: upstream's struct
    /// extract on a parameter attribute, folded when the value is closed or
    /// is the struct value a builtin `__init__` stores, whose fields a
    /// builtin body reads before its struct's field types are resolved.
    pub(super) fn struct_value_field(
        &self,
        object: &Expr,
        field: &str,
    ) -> Option<Result<ParamExpr, TypeError>> {
        let base = self.compile_dependent_ct_expr(object).ok()?;
        self.struct_value_field_of(&base, field)
    }

    /// [`Self::struct_value_field`] over the object already compiled to
    /// `base`.
    fn struct_value_field_of(
        &self,
        base: &ParamExpr,
        field: &str,
    ) -> Option<Result<ParamExpr, TypeError>> {
        if let mojito_types::param_expr::ParamKind::StructValue { fields, .. } = base.kind() {
            // A name no stored field holds is a struct parameter, read off
            // the value's type ([`Self::value_type_argument`]): `self.value`
            // of a field-less `IntLiteral[value]`.
            if fields.iter().all(|(name, _)| name != field)
                && self.value_type_argument(base, field).is_some()
            {
                return None;
            }
            return Some(
                self.param_context
                    .field(base, field, base.meta().clone())
                    .map_err(param_error),
            );
        }
        let (owner, arguments) = self.struct_application(self.value_type(base)?)?;
        // The value's type arguments bind the field's declared type
        // (`_array` of an `Array[SIMDLength, n]`), as a run-time
        // read does.
        let field_ty = self.structs.get(&owner).and_then(|info| {
            info.fields
                .iter()
                .find(|(name, _)| name == field)
                .map(|(_, ty)| self.substitute_at(ty.ty(), info, &arguments))
        })?;
        Some(
            self.param_context
                .field(
                    base,
                    field,
                    mojito_types::param_expr::MetaTy::value(field_ty),
                )
                .map_err(param_error),
        )
    }

    /// `field` read off the compile-time struct value `object`, compiled
    /// once: a stored field ([`Self::struct_value_field`]) or a struct
    /// parameter ([`Self::value_type_argument`]). Compiling the object once
    /// per link keeps a member chain `a.x.x…x` linear in its length.
    fn parameter_value_member(
        &self,
        object: &Expr,
        field: &str,
    ) -> Option<Result<ParamExpr, TypeError>> {
        let base = self.compile_dependent_ct_expr(object).ok()?;
        self.struct_value_field_of(&base, field)
            .or_else(|| self.value_type_argument(&base, field).map(Ok))
    }

    /// The struct parameter `field` read off the compile-time value `base`
    /// of a struct type (`target._mlir_value` over `target:
    /// CompilationTarget`, `value.value` over an auto-parameterized `value:
    /// IntLiteral`): the argument the value's type binds it to, as
    /// upstream resolves the name against the type's parameters. `None`
    /// when `base` is no such value or its struct has no such parameter.
    fn value_type_argument(&self, base: &ParamExpr, field: &str) -> Option<ParamExpr> {
        let (owner, arguments) = mojito_types::types::nominal_parts(base.meta().as_value()?)?;
        let owner = mojito_symbol::symbol::specialization_template(owner).unwrap_or(owner);
        let info = self.structs.get(owner)?;
        let (_, argument) = ParamDecl::aligned_pairs(info.params.decls(), &arguments)
            .find(|(decl, _)| decl.name() == field)?;
        match argument {
            TyArg::Val(_) => argument.value_expr(),
            TyArg::Ty(ty) => Some(self.param_context.type_shape(ty.clone())),
            TyArg::Origin(..) => None,
        }
    }

    /// The compile-time value member `field` of the type `object` names:
    /// upstream's member lookup on a type. Through a type parameter (`T.K`,
    /// `Self.T.K`) it is the member read the elaborator answers per instance,
    /// typed by the bound's requirement; on a struct (`A.K`, `B[4].K`,
    /// `Self.K`) it is the struct's member at the application's arguments,
    /// folded when they are closed. `None` when `object` names no type, or
    /// the member is not a value (an associated type, a method).
    pub(super) fn type_member_value(
        &self,
        object: &Expr,
        field: &str,
    ) -> Option<Result<ParamExpr, TypeError>> {
        if let Some(pack) = self.value_pack_named(object) {
            return self.parameter_list_member(pack, field);
        }
        if let Some(pack) = self.type_pack_named(object) {
            return self.type_list_member(&pack, field);
        }
        let subject = self.member_subject(object)?;
        let asked = self.asked(&subject);
        if asked.type_binder(self.ctx).is_some() {
            let bounds = self.refined_bound(asked).unwrap_or_default();
            // A parameterized requirement is generator-typed, so read
            // unapplied it is the generator the instance's member is
            // (`comptime g = T.get`).
            if let Some(ty) = self.lookup_trait_assoc_value_ty(&bounds, field) {
                let subject = self.param_context.type_shape(subject);
                return Some(Ok(self.param_context.type_member(
                    &subject,
                    field,
                    &[],
                    mojito_types::param_expr::MetaTy::value(ty),
                )));
            }
            let declared = bounds
                .iter()
                .filter_map(|b| self.traits.get(b))
                .any(|info| {
                    info.comptime_members.contains_key(field) || info.methods.contains_key(field)
                });
            // A value of the parameter's type is a `T` value, as the
            // pin reports it; the parameter itself is a value of its
            // bound.
            let value_read = matches!(&object.kind,
                    ExprKind::Identifier(name) if name != "Self" && self.binds(name));
            return (!declared).then(|| {
                Err(TypeError::NoTraitAttribute {
                    trait_name: if value_read {
                        subject.to_string()
                    } else if bounds.is_empty() {
                        "AnyType".to_string()
                    } else {
                        bounds.join(" & ")
                    },
                    attribute: field.to_string(),
                })
            });
        }
        // A trait's own `comptime` requirement, read in its scope.
        if asked.is_self_type(self.ctx) {
            let ty = self.trait_self_value_ty(field)?;
            let subject = self.param_context.type_shape(subject);
            return Some(Ok(self.param_context.type_member(
                &subject,
                field,
                &[],
                mojito_types::param_expr::MetaTy::value(ty),
            )));
        }
        // A declared struct's member, a bridged type's (`StringLiteral`'s
        // `value`) included.
        let applied = self.nominal_struct(self.asked(&subject))?;
        let name = applied.symbol.as_str();
        let arguments = self.held_arguments(&applied.args).ok()?;
        let info = self.structs.get(name)?;
        // A type member is no value, but read through a generator it
        // is first rejected for depending on the unbound parameters.
        if let ExprKind::Identifier(base) = &object.kind
            && let Some(member) = info.associated.get(field)
            && member.as_type().is_some()
            && self.unbound_generator(base).is_some()
            && let Err(error) =
                self.reject_unbound_dependence(base, field, &TyArg::expr(member.clone()))
        {
            return Some(Err(error));
        }
        let value = self
            .struct_value_member(info, &arguments, field)
            .or_else(|| self.struct_generator_member(&subject, info, &arguments, field))
            .or_else(|| {
                self.struct_type_parameter_at(info, &arguments, field)
                    .map(Ok)
            })?;
        Some(value.and_then(|value| {
            // A parameter the application leaves unbound (`Q[_].mut`)
            // has no value to read, as the pin reports.
            if value.is_unsolved() {
                return Err(TypeError::UnboundParameterRead {
                    member: field.to_string(),
                    subject: self.printed_type_with_origins(&subject),
                });
            }
            self.reject_generator_dependence(object, field, &value)
                .map(|()| value)
        }))
    }

    /// `ty`, a trait requirement's type, with its abstract `Self` replaced
    /// by `subject`: the conformer whose witness it is matched against, or
    /// the bound type parameter a call reaches it through. A read of the
    /// trait's own value requirement (`Box[Self.K]`) becomes the subject's
    /// member: the conformer's value, or `T.K` through the bound.
    pub(super) fn substitute_self_members(&self, ty: &Ty, subject: &Ty) -> Ty {
        let substituted = self.substitute_self(ty, subject);
        self.answer_member_reads(&substituted, |shape| {
            matches!(
                shape.kind(),
                mojito_types::param_expr::ParamKind::TypeShape(shape)
                    if self.asked(shape).is_self_type(self.ctx)
            )
            .then(|| subject.clone())
        })
    }

    /// `ty` with every value member read on a concrete struct
    /// (`S[Int, Bool]._types`, `S.K`), as a binder substitution leaves one,
    /// answered by the struct's member at its arguments.
    pub(super) fn answer_concrete_members(&self, ty: &Ty) -> Ty {
        self.answer_member_reads(ty, |shape| {
            let (mojito_types::param_expr::ParamKind::TypeShape(subject)
            | mojito_types::param_expr::ParamKind::Constant(CtValue::Type(subject))) = shape.kind()
            else {
                return None;
            };
            let asked = self.asked(subject);
            (asked.non_pointer_struct(self.ctx).is_some() && !asked.is_symbolic(self.ctx))
                .then(|| subject.clone())
        })
    }

    /// The declared type of a type's value member or value parameter read
    /// (`T._types` through a bound, `S[Int, Bool]._types`,
    /// `TypeList.of[Trait=AnyType, Int].values`), at the type's arguments.
    /// `None` when `expr` reads no member whose annotation names a type; a
    /// pack's `ParameterList` / `TypeList` members type through their
    /// values. A local `comptime` binding of a raw list reads at the
    /// binding's declared type.
    pub(super) fn member_value_type(&self, expr: &Expr) -> Option<Ty> {
        if let ExprKind::Identifier(name) = &expr.kind {
            if let Some(ty) = self.local_comptime_list_type(name) {
                return self.held_type(ty).ok();
            }
            return self
                .local_comptime_value(name)
                .filter(|bound| self.reads_raw_list(bound))
                .and_then(|bound| self.member_value_type(bound));
        }
        let ExprKind::Member { object, field } = &expr.kind else {
            return None;
        };
        if self.value_pack_named(object).is_some() || self.type_pack_named(object).is_some() {
            return None;
        }
        let subject = self.member_subject(object)?;
        let subject = self.asked(&subject);
        if subject.type_binder(self.ctx).is_some() {
            return self.lookup_trait_assoc_value_ty(&self.refined_bound(subject)?, field);
        }
        if subject.is_self_type(self.ctx) {
            return self.trait_self_value_ty(field);
        }
        let (name, arguments) = self.non_simd_application(subject)?;
        self.declared_member_value_ty(self.structs.get(&name)?, &arguments, field)
    }

    /// The result type of the call `expr` spells (`f(x)`, `f[T](x)`,
    /// `o.m(x)`), typed as a run-time expression. `None` for any other
    /// expression.
    pub(super) fn call_result_type(&self, expr: &Expr) -> Option<Ty> {
        matches!(
            expr.kind,
            ExprKind::Call { .. } | ExprKind::Invoke { .. } | ExprKind::MethodCall { .. }
        )
        .then(|| self.run_time_result_type(expr))
        .flatten()
    }

    /// The declared type of the compile-time value member or value
    /// parameter `field` of `info`, at the instance `arguments` name — what
    /// a read of it is typed by when its value spells no type of its own
    /// (a parameter list's `values` is a `KGENParamList[T]`, never a
    /// [`MetaTy::Value`](mojito_types::param_expr::MetaTy)).
    pub(super) fn declared_member_value_ty(
        &self,
        info: &StructInfo,
        arguments: &[TyArg],
        field: &str,
    ) -> Option<Ty> {
        let member = info.associated_value_types.get(field).map(TableType::ty);
        let declared = member.or_else(|| {
            info.params.decls().iter().find_map(|decl| match decl {
                ParamDecl::Value { name, ty, .. } if name == field => Some(ty),
                _ => None,
            })
        })?;
        Some(self.substitute_at(declared, info, arguments))
    }

    /// The value member or value parameter `field` of the `ParameterList` a
    /// value pack is (`vs.size`, `vs.values`), at the pack. `None` when the
    /// bundled struct declares no such value.
    fn parameter_list_member(
        &self,
        pack: ParamExpr,
        field: &str,
    ) -> Option<Result<ParamExpr, TypeError>> {
        let info = self.structs.get(LangItem::ParameterList.linked())?;
        let mojito_types::param_expr::MetaTy::ParamList(element) = pack.meta() else {
            return None;
        };
        let element = element.as_value()?.clone();
        self.struct_value_member(info, &[TyArg::Ty(element), TyArg::expr(pack)], field)
    }

    /// The value member or value parameter `field` of the `TypeList` a type
    /// pack is (`Ts.length`, `Ts.values`), at the pack. `None` when the
    /// bundled struct declares no such value.
    fn type_list_member(
        &self,
        pack: &ParamExpr,
        field: &str,
    ) -> Option<Result<ParamExpr, TypeError>> {
        let type_list = self.type_pack_type_list(pack)?;
        let (name, arguments) = self.struct_application(type_list)?;
        self.struct_value_member(self.structs.get(&name)?, &arguments, field)
    }

    /// The value `field` names on the struct application `arguments`: a
    /// value member at the arguments, else the argument a value parameter
    /// of that name holds (`S[7].n`). `None` when `field` names neither.
    pub(super) fn struct_value_member(
        &self,
        info: &StructInfo,
        arguments: &[TyArg],
        field: &str,
    ) -> Option<Result<ParamExpr, TypeError>> {
        match info.associated.get(field) {
            Some(value) if value.as_type().is_some() => None,
            Some(value) => Some(self.struct_member_at(info, arguments, value)),
            None => self.struct_parameter_at(info, arguments, field),
        }
    }

    /// A struct's parameterized member `field`, type- or value-bodied, read
    /// unapplied (`A.get`, `S[3].plus`, `S.B` over `comptime B[n: Int] =
    /// Box[n]`): the generator its declaration is, upstream's `#kgen.gen`,
    /// at the struct's arguments. Over arguments still symbolic it is the
    /// member read the elaborator answers per instance. `None` when `field`
    /// is no parameterized member with a generator view.
    fn struct_generator_member(
        &self,
        subject: &Ty,
        info: &StructInfo,
        arguments: &[TyArg],
        field: &str,
    ) -> Option<Result<ParamExpr, TypeError>> {
        Some(
            self.struct_member_generator(info, arguments, field)?
                .and_then(|generator| {
                    let context = &self.param_context;
                    if self.generator_is_closed(&generator) {
                        return context
                            .constant(CtValue::Generator(Box::new(generator)))
                            .map_err(param_error);
                    }
                    Ok(context.type_member(
                        &context.type_shape(subject.clone()),
                        field,
                        &[],
                        mojito_types::param_expr::MetaTy::value(generator.ty()),
                    ))
                }),
        )
    }

    /// The type a struct application `arguments` binds at its type
    /// parameter `field` (`type_of(p).T`, `other.T` in a signature), as
    /// upstream reads a value's type parameter through its type. `None`
    /// when `field` names no type parameter of the struct.
    fn struct_type_parameter_at(
        &self,
        info: &StructInfo,
        arguments: &[TyArg],
        field: &str,
    ) -> Option<ParamExpr> {
        let decls = info.decls();
        let index = decls
            .iter()
            .position(|decl| matches!(decl, ParamDecl::Type { .. }) && decl.name() == field)?;
        match ParamDecl::source_argument(&decls, &info.view_arguments(arguments), index)? {
            TyArg::Ty(ty) => Some(self.param_context.type_shape(ty.clone())),
            _ => None,
        }
    }

    /// A struct's parameterized member `field`, type- or value-bodied, as
    /// the generator its declaration is ([`ParameterizedMember::generator_view`]),
    /// its body at the struct application's `arguments`. `None` when
    /// `field` is no parameterized member.
    fn struct_member_generator(
        &self,
        info: &StructInfo,
        arguments: &[TyArg],
        field: &str,
    ) -> Option<Result<mojito_types::ct::GeneratorValue, TypeError>> {
        let (decls, body) = info.parameterized_associated.get(field)?.generator_view();
        Some((|| {
            let mut outer = mojito_types::param_expr::ParamBindings::new();
            self.bind_declared(&mut outer, &info.decls(), &info.view_arguments(arguments))?;
            let context = &self.param_context;
            let body = context
                .replace(&body, &outer)
                .and_then(|replaced| context.fold(&replaced))
                .map(|folded| {
                    context.bind_value_origins(folded, &struct_origin_bindings(info, arguments))
                })
                .map_err(param_error)?;
            Ok(mojito_types::ct::GeneratorValue {
                params: decls.to_vec(),
                body,
            })
        })())
    }

    /// Whether `object.field` reads a struct's parameterized type member
    /// unapplied while an explicit parameter is left to bind: the generator
    /// [`Self::struct_generator_member`] answers, as upstream reads any
    /// parameterized member unapplied, not a type.
    fn reads_type_member_generator(&self, object: &Expr, field: &str) -> bool {
        self.member_subject(object)
            .and_then(|subject| {
                let applied = self.nominal_struct(self.asked(&subject))?;
                let member = self
                    .structs
                    .get(applied.symbol.as_str())?
                    .parameterized_associated
                    .get(field)?;
                Some(
                    matches!(member.template, MemberTemplate::Type { .. })
                        && member.params.iter().any(|param| !param.infer_only),
                )
            })
            .unwrap_or(false)
    }

    /// The pack a collector named by `object` spreads (`args` of `*args:
    /// *Ts`), while the pack is still a parameter.
    pub(super) fn collector_pack(&self, object: &Expr) -> Option<ParamExpr> {
        let ExprKind::Identifier(name) = &object.kind else {
            return None;
        };
        let ty = self.lookup(name)?;
        let storage = ty.dyn_cast::<LiteralStructType>(self.ctx);
        let pack = match storage.as_ref().map(|storage| storage.0.as_slice()) {
            Some([element]) => AstType(*element),
            Some(_) => return None,
            // The register-passable `VariadicPack`'s `__len__()` in a
            // parameter context is its static overload, `Self.Ts.length`.
            None => ty.collector_pack_spread(self.ctx)?,
        };
        self.pack_reference(&pack.pack_binder(self.ctx)?.name)
    }

    /// The length query of a pack that is still a parameter, when `expr`
    /// asks one ([`Self::pack_length_binder`]).
    pub(super) fn pack_length_query(&self, expr: &Expr) -> Option<ParamExpr> {
        let pack = self.pack_length_operand(expr)?;
        Some(
            self.param_context
                .pack_query(&pack, mojito_types::param_expr::PackQuery::Length),
        )
    }

    /// The binder of the pack whose length `expr` asks
    /// ([`Self::pack_length_operand`]).
    pub(super) fn pack_length_binder(&self, expr: &Expr) -> Option<ParamRef> {
        self.pack_length_operand(expr)?.as_decl_ref().cloned()
    }

    /// The pack whose length `expr` asks, as the pin reads it at compile
    /// time: `args.__len__()` of a collector spreading the pack. `len(args)`
    /// is a runtime value, as it is upstream, `len(Ts)` the library `len`'s
    /// application over the pack's `TypeList`, and `Ts.length` that
    /// `TypeList`'s member.
    fn pack_length_operand(&self, expr: &Expr) -> Option<ParamExpr> {
        let ExprKind::MethodCall {
            object,
            method,
            args,
            kwargs,
        } = &expr.kind
        else {
            return None;
        };
        if method != "__len__" || !args.is_empty() || !kwargs.is_empty() {
            return None;
        }
        self.collector_pack(object)
            .filter(|pack| pack.as_decl_ref().is_some())
    }

    /// A condition of the declaration owning `decls` (a struct header's
    /// conditional conformance or `where` clause), compiled with `decls`'
    /// binders open ([`Self::in_param_scope`]): a bare
    /// `Ts.all_conforms_to[Trait]()` is read against `decls`' packs.
    pub(super) fn compile_condition(
        &self,
        decls: &[ParamDecl],
        condition: &Expr,
    ) -> Result<GenericConstraint, TypeError> {
        let compiled = match &condition.kind {
            ExprKind::TupleLit(elements) => match elements.as_slice() {
                [
                    inner,
                    Expr {
                        kind: ExprKind::Str(message),
                        ..
                    },
                ] => GenericConstraint::WithMessage(
                    Box::new(self.compile_declaration_proposition(decls, inner)?),
                    message.clone(),
                ),
                _ => self.compile_where_clause(condition)?,
            },
            _ => self.compile_declaration_proposition(decls, condition)?,
        };
        Ok(compiled)
    }

    /// The `where` clauses of a parameterized member, compiled with its
    /// own binders `decls` open (`types` spelling its type binders, as its
    /// body's scope does); an unparameterized member's
    /// compile in the enclosing scope.
    pub(super) fn member_clauses(
        &self,
        decls: &[ParamDecl],
        types: HashMap<String, Ty>,
        clauses: &[Expr],
    ) -> Result<Vec<GenericConstraint>, TypeError> {
        if decls.is_empty() {
            return clauses
                .iter()
                .map(|condition| self.compile_where_clause(condition))
                .collect();
        }
        self.push_param_scope_as(decls, types)?;
        let compiled = clauses
            .iter()
            .map(|condition| self.compile_where_clause(condition))
            .collect();
        self.pop_param_scope();
        compiled
    }

    /// Compile a declaration-level `where` clause, retaining the optional
    /// diagnostic carried by current Mojo's `(condition, "message")` form.
    /// Only the outer clause may carry a message; tuple expressions nested
    /// inside a proposition remain unsupported constraint syntax. An operand
    /// is what the one builder reads it as: a binder of an open scope its
    /// reference, `Self.<name>` the enclosing struct's, and a name that is
    /// no parameter (a runtime local, an unknown name) the builder's error.
    /// A pack receiver is its binder in an open scope.
    pub(super) fn compile_where_clause(&self, expr: &Expr) -> Result<GenericConstraint, TypeError> {
        let ExprKind::TupleLit(elements) = &expr.kind else {
            return self.compile_generic_constraint(expr);
        };
        let [condition, message] = elements.as_slice() else {
            return Err(TypeError::Unsupported(
                "a diagnostic where clause must be `(condition, \"message\")`".to_string(),
            ));
        };
        let ExprKind::Str(message) = &message.kind else {
            return Err(TypeError::Unsupported(
                "a where-clause diagnostic message must be a string literal".to_string(),
            ));
        };
        Ok(GenericConstraint::WithMessage(
            Box::new(self.compile_generic_constraint(condition)?),
            message.clone(),
        ))
    }

    pub(super) fn compile_generic_constraint(
        &self,
        expr: &Expr,
    ) -> Result<GenericConstraint, TypeError> {
        // A predicate-alias application (`MyPred[T]`) inlines the alias's
        // compiled Bool body with the arguments substituted, so the consuming
        // proposition needs no new constraint form. (Registration forbids an
        // alias shadowing the builtin `IsTrivially*` spellings, so this check
        // never preempts them.)
        if let Some((name, args)) = self.predicate_alias_application(expr) {
            let name = name.to_string();
            return self.apply_predicate_alias(&name, &args);
        }
        // A `TypeList` proposition (`TypeList[Ts.values]().all[P]()`,
        // `TypeList.of[...]().contains[T]()`, ...): symbolic pack receivers
        // lower to pack constraint forms, concrete receivers fold eagerly.
        if let Some(constraint) = self.compile_typelist_proposition(expr)? {
            return Ok(constraint);
        }
        let binary = |left: &Expr, right: &Expr| {
            Ok((
                self.constraint_operand(left)?,
                self.constraint_operand(right)?,
            ))
        };
        Ok(match &expr.kind {
            ExprKind::Bool(value) => GenericConstraint::Bool(*value),
            // `IsTriviallyMovable[T]`, in whichever bracket node it parsed as.
            _ if let Some((name, args)) = expr.bracket_application()
                && let Some(kind) = mojito_types::types::trivial_predicate_name(name) =>
            {
                let [argument] = &*args else {
                    return Err(TypeError::Unsupported(format!(
                        "{name}[T] takes exactly one type argument"
                    )));
                };
                let (operand, attribute) = self.predicate_operand(argument)?;
                let attributes = DeclaredAttributes::of_builtin(
                    &self.seam,
                    name,
                    T_PARAMS,
                    &args,
                    vec![attribute],
                )?;
                self.record_declared_attributes(expr.source_span(), &attributes);
                GenericConstraint::Trivial(kind, operand)
            }
            ExprKind::Prefix(PrefixOp::Not, value) => {
                GenericConstraint::Not(Box::new(self.compile_generic_constraint(value)?))
            }
            ExprKind::Infix(InfixOp::And, left, right) => GenericConstraint::And(
                Box::new(self.compile_generic_constraint(left)?),
                Box::new(self.compile_generic_constraint(right)?),
            ),
            ExprKind::Infix(InfixOp::Or, left, right) => GenericConstraint::Or(
                Box::new(self.compile_generic_constraint(left)?),
                Box::new(self.compile_generic_constraint(right)?),
            ),
            ExprKind::Infix(op, left, right) => {
                let rooted = super::inference::contextual_root_span(right)
                    .and_then(|_| {
                        let _lifting = self.lifting_position();
                        self.compile_dependent_ct_expr(left).ok()
                    })
                    .and_then(|built| self.rooted_contextual_operand(&built, right));
                let right = rooted.as_ref().unwrap_or(right);
                self.reject_type_parameter_comparison(*op, left, right)?;
                let dtypes =
                    matches!(op, InfixOp::Eq | InfixOp::Ne) && self.compares_dtypes(left, right);
                if !dtypes && let Some(compared) = self.struct_comparison(expr, left, right) {
                    return compared;
                }
                let (left, right) = binary(left, right)?;
                if !dtypes
                    && [&left, &right]
                        .into_iter()
                        .any(|operand| self.struct_valued_operand(operand))
                {
                    return Err(struct_comparison_rejection());
                }
                // A KGEN string implements no comparison, which the shared
                // folder reports (`"a".value == "a".value`).
                if let (ConstraintOperand::Value(a), ConstraintOperand::Value(b)) = (&left, &right)
                    && [a, b]
                        .iter()
                        .any(|value| matches!(value, CtValue::KgenString(_)))
                {
                    mojito_types::param_expr::fold::fold_infix(*op, a, b).map_err(param_error)?;
                }
                match op {
                    InfixOp::Eq => GenericConstraint::Eq(left, right),
                    InfixOp::Ne => GenericConstraint::Ne(left, right),
                    InfixOp::Lt => GenericConstraint::Lt(left, right),
                    InfixOp::Le => GenericConstraint::Le(left, right),
                    InfixOp::Gt => GenericConstraint::Gt(left, right),
                    InfixOp::Ge => GenericConstraint::Ge(left, right),
                    _ => {
                        return Err(TypeError::Unsupported(
                            "unsupported generic where proposition".to_string(),
                        ));
                    }
                }
            }
            ExprKind::Call {
                name, args, kwargs, ..
            } if name == "conforms_to" && kwargs.is_empty() && args.len() == 2 => {
                let self_pack = matches!(
                    &args[0].kind,
                    ExprKind::Member { object, .. }
                        if matches!(&object.kind, ExprKind::Member { object: base, .. }
                            if matches!(&base.kind, ExprKind::Identifier(name) if name == "Self"))
                );
                // The subject is a binder in scope, else the type the one
                // builder reads (a concrete type's conformance is a fact),
                // else the builder's error: a runtime local, an unknown
                // name, or a bare struct parameter.
                let (subject, pack) = match (pack_values_projection(&args[0]), &args[0].kind) {
                    (Some(pack), _) if self_pack => (Ok(self.self_binder(pack)), true),
                    (Some(pack), _) => {
                        let id = self
                            .binder_in_scope(pack)
                            .ok_or_else(|| self.unresolved_head(pack))?;
                        // `.values` projects a pack; the pin rejects it over
                        // any other parameter.
                        if !self.names_a_pack_in_scope(pack) {
                            return Err(TypeError::Unsupported(
                                "expected a type or param_list operand".to_string(),
                            ));
                        }
                        (
                            Ok(ParamRef {
                                id,
                                name: pack.into(),
                            }),
                            true,
                        )
                    }
                    (None, ExprKind::Identifier(param))
                        if let Some(binder) = self.type_binder_in_scope(param) =>
                    {
                        (Ok(binder), false)
                    }
                    (None, ExprKind::Member { object, field }) if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self") => {
                        (Ok(self.self_binder(field)), false)
                    }
                    _ => match self.comptime_type_operand(&args[0])? {
                        Some(ty) => (self.type_binder(self.asked(&ty)).ok_or(ty), false),
                        None => {
                            return Err(self
                                .compile_dependent_ct_expr(&args[0])
                                .err()
                                .unwrap_or_else(|| {
                                    TypeError::Unsupported(
                                        "conforms_to requires a parameter name".to_string(),
                                    )
                                }));
                        }
                    },
                };
                // A composition (`Deinitable & Movable`) is the conjunction
                // of its traits' conformances.
                let Some(trait_names) = self.conformance_traits(&args[1]) else {
                    return Err(TypeError::Unsupported(
                        "conforms_to requires a trait name".to_string(),
                    ));
                };
                let conjuncts = trait_names?
                    .iter()
                    .map(|trait_name| {
                        let param = match &subject {
                            Ok(param) => param,
                            Err(ty) => {
                                return match self.conformance(self.asked(ty), trait_name) {
                                    Conformance::Proven => Ok(GenericConstraint::Bool(true)),
                                    Conformance::Refuted => Ok(GenericConstraint::Bool(false)),
                                    Conformance::Unknown => Err(TypeError::Unsupported(
                                        "conforms_to requires a parameter name".to_string(),
                                    )),
                                };
                            }
                        };
                        let operand = ConstraintOperand::Param(param.clone());
                        Ok(GenericConstraint::conforms(
                            if pack {
                                ConstraintOperand::Values(Box::new(operand))
                            } else {
                                operand
                            },
                            trait_name,
                        ))
                    })
                    .collect::<Result<Vec<_>, TypeError>>()?;
                overload_support::fold_constraint_conjunction(&conjuncts)
            }
            // Any other `Bool` parameter expression (`dtype.is_floating_point()`)
            // holds where it is `True`. A call of an ordinary callable
            // (`k.near(K(0), 2)`) is its kept application, which only a
            // matching clause or `comptime if` arm proves, as at the pin.
            _ => {
                let _lifting = self.lifting_position();
                self.compile_dependent_ct_expr(expr)
            }
            .ok()
            .filter(|built| *built.meta() == MetaTy::bool())
            .map(|built| {
                GenericConstraint::Eq(
                    built.as_constant().map_or_else(
                        || ConstraintOperand::Expr(built.clone()),
                        |value| ConstraintOperand::Value(value.clone()),
                    ),
                    ConstraintOperand::Value(CtValue::Bool(true)),
                )
            })
            .ok_or_else(|| {
                TypeError::Unsupported("unsupported generic where proposition".to_string())
            })?,
        })
    }

    /// Recognize and lower a `TypeList` Bool proposition in a constraint
    /// position, or `None` when the expression is not TypeList-shaped. The
    /// supported members are the current-vocabulary subset: `any`/`all`
    /// (per-element predicates), `all_conforms_to` (the trait form), and
    /// `contains`; `length` (with its deprecated `size` alias) is an operand,
    /// handled by `constraint_operand`.
    pub(super) fn compile_typelist_proposition(
        &self,
        expr: &Expr,
    ) -> Result<Option<GenericConstraint>, TypeError> {
        let ExprKind::Invoke {
            callee,
            param_args,
            args,
            kwargs,
        } = &expr.kind
        else {
            return Ok(None);
        };
        if !args.is_empty() || !kwargs.is_empty() {
            return Ok(None);
        }
        let ExprKind::Member { object, field } = &callee.kind else {
            return Ok(None);
        };
        let Some(receiver) = self.typelist_receiver(object)? else {
            return Ok(None);
        };
        let single = |what: &str| -> Result<&mojito_ast::ast::ParamArg, TypeError> {
            match param_args.as_slice() {
                [only] => Ok(only),
                _ => Err(TypeError::Unsupported(format!(
                    "TypeList.{what} takes exactly one compile-time argument"
                ))),
            }
        };
        Ok(Some(match field.as_str() {
            "all_conforms_to" => {
                let trait_name = match single("all_conforms_to")? {
                    mojito_ast::ast::ParamArg::Value(Expr {
                        kind: ExprKind::Identifier(name),
                        ..
                    }) => name.as_str(),
                    _ => {
                        return Err(TypeError::Unsupported(
                            "TypeList.all_conforms_to requires a trait name".to_string(),
                        ));
                    }
                };
                self.check_trait_name(trait_name)?;
                match receiver {
                    TypeListReceiver::Pack(param) => GenericConstraint::conforms(
                        ConstraintOperand::Values(Box::new(ConstraintOperand::Param(param))),
                        trait_name,
                    ),
                    TypeListReceiver::Concrete(types) => GenericConstraint::Bool(
                        types
                            .iter()
                            .all(|ty| self.conforms_to(self.asked(ty), trait_name)),
                    ),
                    TypeListReceiver::Derived(list) => {
                        return Err(derived_list_query(&list, field));
                    }
                }
            }
            member @ ("any" | "all") => {
                let all = member == "all";
                let predicate = match single(member)? {
                    mojito_ast::ast::ParamArg::Value(Expr {
                        kind: ExprKind::Identifier(name),
                        ..
                    }) => {
                        if let Some(kind) = mojito_types::types::trivial_predicate_name(name) {
                            mojito_types::types::PackPredicateRef::Trivial(kind)
                        } else if matches!(self.predicate_alias(name), Some((decls, _)) if decls.len() == 1)
                        {
                            mojito_types::types::PackPredicateRef::Alias(name.clone())
                        } else {
                            return Err(TypeError::Unsupported(format!(
                                "TypeList.{member} requires an IsTrivially* predicate or a \
                                 one-parameter Bool-bodied comptime alias"
                            )));
                        }
                    }
                    _ => {
                        return Err(TypeError::Unsupported(format!(
                            "TypeList.{member} requires a predicate name"
                        )));
                    }
                };
                match receiver {
                    TypeListReceiver::Pack(param) => GenericConstraint::PackPredicate {
                        operand: ConstraintOperand::Param(param),
                        predicate,
                        all,
                    },
                    TypeListReceiver::Concrete(types) => {
                        let holds = |ty: &Ty| self.eval_pack_predicate(&predicate, ty);
                        GenericConstraint::Bool(if all {
                            types.iter().all(holds)
                        } else {
                            types.iter().any(holds)
                        })
                    }
                    TypeListReceiver::Derived(list) => {
                        return Err(derived_list_query(&list, field));
                    }
                }
            }
            "contains" => {
                let (element, attribute) = self.predicate_operand(single("contains")?)?;
                let attributes = DeclaredAttributes::of_builtin(
                    &self.seam,
                    &format!("{}.contains", LangItem::TypeList.name()),
                    T_PARAMS,
                    param_args,
                    vec![attribute],
                )?;
                self.record_declared_attributes(expr.source_span(), &attributes);
                match receiver {
                    TypeListReceiver::Pack(param) => GenericConstraint::PackContains {
                        operand: ConstraintOperand::Param(param),
                        element,
                    },
                    TypeListReceiver::Concrete(types) => match element {
                        ConstraintOperand::Type(needle) => {
                            GenericConstraint::Bool(types.contains(&needle))
                        }
                        _ => {
                            return Err(TypeError::Unsupported(
                                "TypeList.contains on a concrete list requires a concrete type"
                                    .to_string(),
                            ));
                        }
                    },
                    TypeListReceiver::Derived(list) => {
                        return Err(derived_list_query(&list, field));
                    }
                }
            }
            _ => return Ok(None),
        }))
    }

    /// The parameter list a `TypeList` receiver denotes.
    pub(super) fn receiver_list(&self, receiver: TypeListReceiver) -> Result<ParamExpr, TypeError> {
        match receiver {
            TypeListReceiver::Pack(pack) => self.pack_reference(&pack.name).ok_or_else(|| {
                TypeError::SymbolicBoundary(format!("pack '{}' is not in scope", pack.name))
            }),
            TypeListReceiver::Concrete(types) => Ok(self.param_context.type_list(types)),
            TypeListReceiver::Derived(list) => Ok(list),
        }
    }

    /// Whether `expr` reads a compile-time literal's `value` parameter
    /// (`"None".value`, `(4).value`, or `s.value` over a value parameter
    /// `s`), a KGEN string or POP literal attribute with no run-time form.
    pub(super) fn reads_literal_value(&self, expr: &Expr) -> bool {
        matches!(&expr.kind, ExprKind::Member { field, .. }
            if field == mojito_types::ct::LITERAL_VALUE_MEMBER)
            && self
                .compile_dependent_ct_expr(expr)
                .ok()
                .and_then(|value| self.value_type(&value))
                .is_some_and(|ty| {
                    ty.isa::<StringType>(self.ctx)
                        || ty.isa::<IntLiteralType>(self.ctx)
                        || ty.isa::<FloatLiteralType>(self.ctx)
                })
    }

    /// Whether `expr` builds an untyped attribute, upstream's compile-time
    /// `!kgen.deferred` value: `` __mlir_attr.`#…` ``, its bracketed form,
    /// or a call returning one (`flag._mlir_attr()`).
    pub(super) fn builds_attribute(&self, expr: &Expr) -> bool {
        let candidate = match &expr.kind {
            ExprKind::Member { object, .. } => {
                matches!(&object.kind, ExprKind::Identifier(name) if name == "__mlir_attr")
            }
            _ if expr
                .bracket_application()
                .is_some_and(|(name, _)| name == "__mlir_attr") =>
            {
                true
            }
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } => true,
            _ => false,
        };
        // Asking compiles the expression, so a call that builds no
        // attribute (`comptime d = L(6)`) leaves nothing of the question
        // behind for its own binding.
        candidate
            && self.probe(|| {
                let _lifting = self.lifting_position();
                self.compile_dependent_ct_expr(expr)
                    .is_ok_and(|value| self.is_value_of::<DeferredType>(&value))
            })
    }

    /// Whether `expr` reads a closed raw list off a struct's parameter
    /// (`ParameterList.of[4, 5].values`), a compile-time-only value.
    pub(super) fn reads_raw_list(&self, expr: &Expr) -> bool {
        self.member_value_type(expr)
            .is_some_and(|ty| self.asked(&ty).isa::<ParamListType>(self.ctx))
            && self
                .fold_ct_expr(expr)
                .is_ok_and(|value| matches!(value.as_constant(), Some(CtValue::Tuple(_))))
    }

    /// The list a spread's operand denotes (`Ts.reverse()` in
    /// `Tuple[*Ts.reverse()]`), or `None` when it is no type list.
    pub(super) fn type_list_operand(&self, operand: &Expr) -> Result<Option<ParamExpr>, TypeError> {
        Ok(self.typed_type_list_operand(operand)?.map(|(list, _)| list))
    }

    /// [`Self::type_list_operand`] with the meta-type of its elements
    /// ([`Self::typed_typelist_receiver`]).
    fn typed_type_list_operand(
        &self,
        operand: &Expr,
    ) -> Result<Option<(ParamExpr, MetaTy)>, TypeError> {
        self.typed_typelist_receiver(operand)?
            .map(|(receiver, element)| Ok((self.receiver_list(receiver)?, element)))
            .transpose()
    }

    /// The list a `_concat` operand denotes, with its elements' meta-type:
    /// the `.values` of a type list, or the element types a specialization
    /// wrote in a bound pack's place.
    fn type_list_values(&self, values: &Expr) -> Result<(ParamExpr, MetaTy), TypeError> {
        let operand = match &values.kind {
            ExprKind::Member { object, field } if field == "values" => object,
            _ => values,
        };
        self.typed_type_list_operand(operand)?.ok_or_else(|| {
            TypeError::Unsupported("TypeList._concat takes the '.values' of type lists".to_string())
        })
    }

    /// A `TypeList` receiver in a constraint position: an enclosing pack
    /// parameter itself (upstream's `Ts.all_conforms_to[..]()` / `Self.Ts`),
    /// a construction of the bundled struct (`TypeList[Ts.values]()`,
    /// `TypeList[Trait=AnyType, T._types]()`) over the raw list its
    /// `values` binds, or the concrete constructor
    /// (`TypeList.of[Trait=..., T1, ..., Tn]()`) whose element types resolve
    /// immediately.
    pub(super) fn typelist_receiver(
        &self,
        expr: &Expr,
    ) -> Result<Option<TypeListReceiver>, TypeError> {
        Ok(self
            .typed_typelist_receiver(expr)?
            .map(|(receiver, _)| receiver))
    }

    /// [`Self::typelist_receiver`] with the meta-type of the elements the
    /// receiver reads: its `TypeList` type's `Trait` argument
    /// ([`MetaTy::Trait`]), a pack's declared trait, a reversal's operand's,
    /// and a concatenation's when its parts share one, as upstream infers
    /// one `Trait` for `_concat`; otherwise a plain type.
    pub(super) fn typed_typelist_receiver(
        &self,
        expr: &Expr,
    ) -> Result<Option<(TypeListReceiver, MetaTy)>, TypeError> {
        let is_enclosing_pack = |name: &str| {
            self.enclosing_type_params
                .iter()
                .any(|parameter| parameter.name.strip_prefix('*') == Some(name))
        };
        let derived = |list: Result<ParamExpr, mojito_types::param_expr::ParamError>,
                       element: MetaTy| {
            list.map(|list| Some((type_list_receiver(list), element)))
                .map_err(param_error)
        };
        let pack = |reference: ParamRef| {
            let element = self
                .pack_reference(&reference.name)
                .and_then(|pack| self.type_pack_trait(&pack))
                .map_or(MetaTy::Type, |trait_value| {
                    self.trait_argument_meta(&trait_value)
                });
            (TypeListReceiver::Pack(reference), element)
        };
        match &expr.kind {
            ExprKind::Identifier(name) if !is_enclosing_pack(name) => {
                match self.local_comptime_value(name) {
                    Some(bound) => self.typed_typelist_receiver(bound),
                    None => Ok(None),
                }
            }
            // A value pack's list is a `ParameterList`, never a `TypeList`.
            ExprKind::Identifier(name) if self.value_pack_in_scope(name).is_some() => Ok(None),
            ExprKind::Identifier(name) => Ok(Some(pack(ParamRef {
                id: self
                    .binder_in_scope(name)
                    .ok_or_else(|| self.unresolved_head(name))?,
                name: name.as_str().into(),
            }))),
            // The element types a specialization wrote in a bound pack's
            // place.
            ExprKind::TupleLit(elements) => Ok(elements
                .iter()
                .map(|element| self.comptime_type_operand(element).ok().flatten())
                .collect::<Option<Vec<_>>>()
                .map(|types| (TypeListReceiver::Concrete(types), MetaTy::Type))),
            ExprKind::MethodCall {
                object,
                method,
                args,
                kwargs,
            } if method == "reverse" && args.is_empty() && kwargs.is_empty() => {
                match self.typed_type_list_operand(object)? {
                    Some((list, element)) => {
                        derived(self.param_context.list_reverse(&list), element)
                    }
                    None => Ok(None),
                }
            }
            ExprKind::Invoke {
                callee,
                param_args,
                args,
                kwargs,
            } if args.is_empty()
                && kwargs.is_empty()
                && matches!(&callee.kind, ExprKind::Member { object, field }
                    if field == "_concat"
                        && matches!(&object.kind, ExprKind::Identifier(name) if name == LangItem::TypeList.linked())) =>
            {
                let (lists, elements): (Vec<_>, Vec<_>) = param_args
                    .iter()
                    .map(|argument| match argument {
                        mojito_ast::ast::ParamArg::Value(values) => self.type_list_values(values),
                        mojito_ast::ast::ParamArg::Named { .. } => Err(TypeError::Unsupported(
                            "TypeList._concat takes the '.values' of type lists".to_string(),
                        )),
                    })
                    .collect::<Result<Vec<_>, _>>()?
                    .into_iter()
                    .unzip();
                let element = match elements.split_first() {
                    Some((first, rest)) if rest.iter().all(|element| element == first) => {
                        first.clone()
                    }
                    _ => MetaTy::Type,
                };
                derived(self.param_context.list_concat(&lists), element)
            }
            ExprKind::Member { object, field } if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self") => {
                Ok(is_enclosing_pack(field).then(|| pack(self.self_binder(field))))
            }
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if name == LangItem::TypeList.linked() && args.is_empty() && kwargs.is_empty() => {
                let (ty, _) = self.applied_type(name, param_args)?;
                self.type_list_construction(&ty).map_or(Ok(None), |values| {
                    derived(argument_binding(&values), self.type_list_trait(&ty))
                })
            }
            // A construction through a member alias (`TypeList.of[Trait=
            // AnyType, Int]()`): the list the type it names binds.
            ExprKind::Invoke {
                callee,
                param_args,
                args,
                kwargs,
            } if args.is_empty() && kwargs.is_empty() => {
                // The member's base names a struct, applied or not.
                let ExprKind::Member {
                    object,
                    field: member,
                } = &callee.kind
                else {
                    return Ok(None);
                };
                let root = match &object.kind {
                    ExprKind::Index { object, .. } | ExprKind::MultiIndex { object, .. } => object,
                    _ => object,
                };
                if !matches!(&root.kind, ExprKind::Identifier(name)
                    if !self.binds(name) && self.structs.contains_key(name))
                {
                    return Ok(None);
                }
                let ty = self.member_type(object, member, param_args)?;
                self.type_list_construction(&ty).map_or(Ok(None), |values| {
                    derived(argument_binding(&values), self.type_list_trait(&ty))
                })
            }
            _ => Ok(None),
        }
    }

    /// Lower a Bool-bodied generic comptime alias (a predicate alias). The
    /// body compiles through the ordinary constraint algebra with the alias's
    /// own parameters symbolic. The declaration must stay inside the predicate
    /// subset — no packs, no defaults, no bounds beyond `AnyType` — because an
    /// application inlines only the body: a declared bound the inlined
    /// proposition would not re-check cannot be silently dropped.
    pub(super) fn compile_predicate_alias_body(
        &self,
        decls: &[ParamDecl],
        value: &Expr,
    ) -> Result<GenericConstraint, TypeError> {
        for decl in decls {
            let unsupported = |what: &str| {
                TypeError::Unsupported(format!("{what} on a Bool-bodied comptime alias parameter"))
            };
            match decl {
                ParamDecl::Type {
                    bounds,
                    callable_bound,
                    default,
                    variadic,
                    ..
                } => {
                    if *variadic {
                        return Err(unsupported("a variadic pack"));
                    }
                    if callable_bound.is_some() {
                        return Err(unsupported("a callable bound"));
                    }
                    if default.is_some() {
                        return Err(unsupported("a default"));
                    }
                    if bounds.iter().any(|bound| bound != "AnyType") {
                        return Err(TypeError::Unsupported(
                            "a Bool-bodied comptime alias parameter takes no bound beyond \
                             AnyType; spell the requirement in the body"
                                .to_string(),
                        ));
                    }
                }
                ParamDecl::Value {
                    default,
                    callable_default,
                    variadic,
                    ..
                } => {
                    if *variadic {
                        return Err(unsupported("a variadic pack"));
                    }
                    if default.is_some() || callable_default.is_some() {
                        return Err(unsupported("a default"));
                    }
                }
                ParamDecl::Origin { .. } => return Err(unsupported("an origin parameter")),
            }
        }
        let constraint = self
            .in_param_scope(decls, |this| this.compile_generic_constraint(value))
            .map_err(|error| match &error {
                TypeError::Unsupported(message)
                    if message == "unsupported generic where proposition" =>
                {
                    TypeError::Unsupported(
                        "a generic comptime alias must be defined by a type or a Bool proposition"
                            .to_string(),
                    )
                }
                _ => error,
            })?;
        let declared: HashSet<&ParamId> = decls
            .iter()
            .map(mojito_types::types::ParamDecl::id)
            .collect();
        validate_predicate_params(&constraint, &declared)?;
        Ok(constraint)
    }

    /// Recognize a predicate-alias application expression (`MyPred[T]`,
    /// any bracket application over its name), returning the alias name and
    /// its arguments. `None` when the expression is not an application of a
    /// registered predicate alias.
    pub(super) fn predicate_alias_application<'e>(
        &self,
        expr: &'e Expr,
    ) -> Option<(&'e str, Vec<mojito_ast::ast::ParamArg>)> {
        let (name, args) = expr.bracket_application()?;
        self.predicate_alias(name)?;
        Some((name, args.into_owned()))
    }

    /// The Bool a predicate-alias application read as a value denotes
    /// (`IsSmall[Int]`, `positive[k]`): its proposition at the arguments,
    /// a constant when they decide it. `None` when `expr` applies no
    /// predicate alias.
    pub(super) fn predicate_alias_value(
        &self,
        expr: &Expr,
    ) -> Option<Result<ParamExpr, TypeError>> {
        let (name, args) = self.predicate_alias_application(expr)?;
        // A binder an argument names stays symbolic: a value binder its
        // reference, a type binder the type it denotes, whose conformance
        // and triviality stay the propositions the instance answers.
        let types: Vec<(ParamId, TyArg)> = self
            .in_scope_type_binders()
            .into_iter()
            .map(|(id, ty)| (id, TyArg::Ty(ty)))
            .collect();
        let symbolic: Vec<(ParamId, TyArg)> = self
            .param_scopes
            .borrow()
            .values
            .iter()
            .take(self.param_depth())
            .flat_map(HashMap::values)
            .filter_map(|reference| {
                let id = reference.as_decl_ref()?.id.clone();
                Some((id, TyArg::expr(reference.clone())))
            })
            .chain(types.iter().cloned())
            .collect();
        let environment = ConstraintEnvironment::by_id(
            symbolic.iter().map(|(id, argument)| (id.clone(), argument)),
        );
        Some(
            self.apply_predicate_alias(name, &args)
                .and_then(|constraint| {
                    let proposition = self
                        .constraint_proposition(&constraint, &environment)
                        .map_err(param_error)?;
                    let mut undecided = false;
                    proposition.visit(&mut |node| {
                        undecided |= matches!(
                            node.kind(),
                            mojito_types::param_expr::ParamKind::Hole { .. }
                                | mojito_types::param_expr::ParamKind::Unsolved
                        );
                    });
                    if undecided {
                        return Err(TypeError::Unsupported(format!(
                            "the Bool-valued comptime alias '{name}' read as a value over a type \
                     parameter"
                        )));
                    }
                    Ok(proposition)
                }),
        )
    }

    /// The compiled Bool body of a registered predicate alias, or `None` when
    /// the name is unknown or names a type- or value-bodied alias.
    pub(super) fn predicate_alias(&self, name: &str) -> Option<(&[ParamDecl], &GenericConstraint)> {
        let alias = self.comptime_aliases.get(name)?;
        match &alias.body {
            AliasBody::Predicate(constraint) => Some((alias.params.decls(), constraint)),
            AliasBody::Type(_)
            | AliasBody::Value(_)
            | AliasBody::Generator
            | AliasBody::OriginValue => None,
        }
    }

    /// Expand a predicate-alias application into the consuming proposition:
    /// bind each argument to the declared parameter and substitute it through
    /// the alias's compiled body. A type binding folds `conforms_to` to the
    /// answer the binding's type already has.
    pub(super) fn apply_predicate_alias(
        &self,
        name: &str,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<GenericConstraint, TypeError> {
        let (decls, template) = self
            .predicate_alias(name)
            .expect("guarded by predicate_alias");
        if args.len() != decls.len() {
            return Err(TypeError::Unsupported(format!(
                "{name}[...] takes exactly {} argument(s)",
                decls.len()
            )));
        }
        let (decls, template) = (decls.to_vec(), template.clone());
        let mut bindings = HashMap::new();
        for (decl, argument) in decls.iter().zip(args) {
            bindings.insert(decl.id().clone(), self.predicate_operand(argument)?.0);
        }
        self.substitute_predicate(&template, &bindings)
    }

    /// Substitute predicate-alias application bindings through the compiled
    /// body. Operand parameters rename or bake in the bound operand; a
    /// `Conforms` over a parameter bound to a type folds to its truth value.
    fn substitute_predicate(
        &self,
        constraint: &GenericConstraint,
        bindings: &HashMap<ParamId, ConstraintOperand>,
    ) -> Result<GenericConstraint, TypeError> {
        use GenericConstraint::{
            And, Bool, Conforms, Eq, Ge, Gt, Le, Located, Lt, Ne, Not, Or, PackContains,
            PackPredicate, Trivial, WithMessage,
        };
        let operand = |operand: &ConstraintOperand| match operand {
            ConstraintOperand::Param(param) => bindings.get(&param.id).cloned().ok_or_else(|| {
                TypeError::Unsupported(format!(
                    "a Bool-bodied comptime alias may reference only its own parameters \
                     ('{param}' is not declared)"
                ))
            }),
            other => Ok(other.clone()),
        };
        Ok(match constraint {
            WithMessage(inner, message) => WithMessage(
                Box::new(self.substitute_predicate(inner, bindings)?),
                message.clone(),
            ),
            Located(inner, location) => Located(
                Box::new(self.substitute_predicate(inner, bindings)?),
                location.clone(),
            ),
            Bool(value) => Bool(*value),
            Not(inner) => Not(Box::new(self.substitute_predicate(inner, bindings)?)),
            And(left, right) => And(
                Box::new(self.substitute_predicate(left, bindings)?),
                Box::new(self.substitute_predicate(right, bindings)?),
            ),
            Or(left, right) => Or(
                Box::new(self.substitute_predicate(left, bindings)?),
                Box::new(self.substitute_predicate(right, bindings)?),
            ),
            Conforms {
                operand: ConstraintOperand::Values(_),
                ..
            }
            | PackPredicate { .. }
            | PackContains { .. } => {
                return Err(TypeError::Unsupported(
                    "a pack projection in a Bool-bodied comptime alias".to_string(),
                ));
            }
            Conforms {
                operand: subject,
                trait_name,
            } => match operand(subject)? {
                ConstraintOperand::Param(param) => Conforms {
                    operand: ConstraintOperand::Param(param),
                    trait_name: trait_name.clone(),
                },
                ConstraintOperand::Type(ty) => Bool(self.conforms_to(self.asked(&ty), trait_name)),
                ConstraintOperand::Value(_)
                | ConstraintOperand::PackLength(_)
                | ConstraintOperand::Values(_)
                | ConstraintOperand::Expr(_) => {
                    return Err(TypeError::Unsupported(format!(
                        "conforms_to in a comptime alias requires a type argument for '{subject}'"
                    )));
                }
            },
            Trivial(kind, inner) => Trivial(*kind, operand(inner)?),
            Eq(left, right) => Eq(operand(left)?, operand(right)?),
            Ne(left, right) => Ne(operand(left)?, operand(right)?),
            Lt(left, right) => Lt(operand(left)?, operand(right)?),
            Le(left, right) => Le(operand(left)?, operand(right)?),
            Gt(left, right) => Gt(operand(left)?, operand(right)?),
            Ge(left, right) => Ge(operand(left)?, operand(right)?),
        })
    }

    /// A single argument of a comptime predicate (`IsTrivially*` or a
    /// predicate-alias application): a bare name of a type binder in scope
    /// is that binder (as `conforms_to` compiles its subject); any other
    /// annotation resolves as a concrete type.
    fn predicate_operand(
        &self,
        argument: &mojito_ast::ast::ParamArg,
    ) -> Result<(ConstraintOperand, Option<TyArg>), TypeError> {
        let operand = match argument {
            mojito_ast::ast::ParamArg::Value(expr) => self.constraint_operand(expr)?,
            mojito_ast::ast::ParamArg::Named { .. } => {
                return Err(TypeError::Unsupported(
                    "a comptime predicate takes positional arguments".to_string(),
                ));
            }
        };
        let attribute = match &operand {
            ConstraintOperand::Type(ty) => bracket_attribute(argument, &TyArg::Ty(ty.clone())),
            _ => None,
        };
        Ok((operand, attribute))
    }

    pub(super) fn constraint_operand(&self, expr: &Expr) -> Result<ConstraintOperand, TypeError> {
        // `TypeList[Ts.values]().length` is an Int operand (the removed
        // `size` alias rejects like any unknown member); `len(...)` of the
        // same list is the library `len`'s application.
        let length_receiver = match &expr.kind {
            ExprKind::Member { object, field } if field == "length" => Some(&**object),
            _ => None,
        };
        // Any other member of a `TypeList` value is unknown, `size` included.
        if let ExprKind::Member { object, field } = &expr.kind
            && field != "length"
            && self.typelist_receiver(object)?.is_some()
        {
            return Err(TypeError::Unsupported(format!(
                "compile-time 'TypeList' value has no field '{field}'"
            )));
        }
        // A type pack's `Ts.length` is its `TypeList`'s member.
        if let ExprKind::Member { object, field } = &expr.kind
            && field == "length"
            && self.type_pack_named(object).is_some()
            && let Some(member) = self.type_member_value(object, field)
        {
            return Ok(ConstraintOperand::Expr(member?));
        }
        if let Some(object) = length_receiver
            && let Some(receiver) = self.typelist_receiver(object)?
        {
            return Ok(match receiver {
                TypeListReceiver::Pack(param) => {
                    ConstraintOperand::PackLength(Box::new(ConstraintOperand::Param(param)))
                }
                TypeListReceiver::Concrete(types) => {
                    ConstraintOperand::Value(CtValue::Int(types.len() as i64))
                }
                TypeListReceiver::Derived(list) => ConstraintOperand::Expr(
                    self.param_context.list_length(&list).map_err(param_error)?,
                ),
            });
        }
        // `args.__len__()` of a collector spreading a pack that is still a
        // parameter is that pack's length.
        if matches!(&expr.kind, ExprKind::MethodCall { .. })
            && let Some(pack) = self.pack_length_binder(expr)
        {
            return Ok(ConstraintOperand::PackLength(Box::new(
                ConstraintOperand::Param(pack),
            )));
        }
        Ok(match &expr.kind {
            // A type operand is the type the one builder reads (`String` the
            // nominal struct, as a `T == String` comparison means it), a type
            // parameter its binder.
            _ if let Some(ty) = self.comptime_type_operand(expr)? => self
                .type_binder(self.asked(&ty))
                .map_or(ConstraintOperand::Type(ty), ConstraintOperand::Param),
            // A value binder in scope is its reference, and a local
            // `comptime` over the binders (`comptime k = n + 1`) the
            // parameter expression it names.
            ExprKind::Identifier(name)
                if let Some(expression) = self.value_parameter_in_scope(name) =>
            {
                match expression.as_decl_ref() {
                    Some(reference) => ConstraintOperand::Param(reference.clone()),
                    None => ConstraintOperand::Expr(expression),
                }
            }
            // Any other name is what the builder reads it as: a module
            // constant its value, a binder its reference; a runtime local,
            // an unknown name, or a bare struct parameter its error.
            ExprKind::Identifier(_) => {
                let expression = self.compile_dependent_ct_expr(expr)?;
                match expression.as_constant() {
                    Some(value) => ConstraintOperand::Value(value.clone()),
                    None => expression.as_decl_ref().map_or_else(
                        || ConstraintOperand::Expr(expression.clone()),
                        |reference| ConstraintOperand::Param(reference.clone()),
                    ),
                }
            }
            ExprKind::Member { object, field } if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self") => {
                ConstraintOperand::Param(self.self_binder(field))
            }
            ExprKind::Int(value) => ConstraintOperand::Value(CtValue::IntLiteral(value.clone())),
            ExprKind::Bool(value) => ConstraintOperand::Value(CtValue::Bool(*value)),
            ExprKind::Str(value) => ConstraintOperand::Value(CtValue::Str(value.clone())),
            // Arithmetic over value parameters (`n + 1`), an element of a
            // compile-time list (`XS[0]`), through the same builder a
            // dependent type argument uses. A name it cannot type — a
            // parameter whose scope is not open here — is the explicit
            // unsupported operand, never an untyped symbol.
            ExprKind::Index { .. }
            | ExprKind::Infix(
                InfixOp::Add
                | InfixOp::Sub
                | InfixOp::Mul
                | InfixOp::Div
                | InfixOp::FloorDiv
                | InfixOp::Mod
                | InfixOp::Pow
                | InfixOp::Shl,
                _,
                _,
            )
            | ExprKind::Prefix(PrefixOp::Neg, _)
            | ExprKind::Member { .. } => match self.compile_dependent_ct_expr(expr) {
                Ok(expression) => match expression.as_constant() {
                    Some(value) => ConstraintOperand::Value(value.clone()),
                    None => ConstraintOperand::Expr(expression),
                },
                Err(TypeError::NotComptime(_)) => {
                    return Err(TypeError::Unsupported(
                        "unsupported generic constraint operand".to_string(),
                    ));
                }
                Err(error) => return Err(error),
            },
            // A call of a builtin callable is its body's expression.
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } | ExprKind::Invoke { .. }
                if let Some(expression) = self.called_application(expr).filter(|expression| {
                    !matches!(
                        expression.kind(),
                        mojito_types::param_expr::ParamKind::Apply { .. }
                            | mojito_types::param_expr::ParamKind::StructValue { .. }
                    )
                }) =>
            {
                match expression.as_constant() {
                    Some(value) => ConstraintOperand::Value(value.clone()),
                    None => ConstraintOperand::Expr(expression),
                }
            }
            _ => {
                return Err(TypeError::Unsupported(
                    "unsupported generic constraint operand".to_string(),
                ));
            }
        })
    }

    pub(super) fn validate_generic_constraints(
        &self,
        name: &str,
        decls: &[ParamDecl],
        arguments: &[TyArg],
    ) -> Result<(), TypeError> {
        let environment = ConstraintEnvironment::declared(decls, arguments);
        for constraint in decls.iter().flat_map(ParamDecl::constraints) {
            self.validate_constraint_in_environment(name, constraint, &environment)?;
        }
        Ok(())
    }

    /// What a declaration assumes inside its own body: the conjuncts of each
    /// of its `where` clauses that is still a proposition once its own
    /// parameters stand for themselves.
    pub(super) fn declared_propositions(&self, decls: &[ParamDecl]) -> Vec<ParamExpr> {
        let arguments = params_as_args(decls);
        let environment = ConstraintEnvironment::declared(decls, &arguments);
        decls
            .iter()
            .flat_map(ParamDecl::constraints)
            .filter_map(
                |constraint| match self.constraint_verdict(constraint, &environment) {
                    Ok(ConstraintVerdict::Residual(proposition)) => Some(conjuncts(&proposition)),
                    _ => None,
                },
            )
            .flatten()
            .collect()
    }

    /// [`Self::declared_propositions`] for a method: its own compiled,
    /// bound `where` clauses, over the struct's parameters (`Self.n`) and
    /// its own.
    pub(super) fn method_propositions(
        &self,
        constraints: &[GenericConstraint],
        method_decls: &[ParamDecl],
    ) -> Vec<ParamExpr> {
        let struct_decls = self.self_decls.clone();
        let struct_arguments = params_as_args(&struct_decls);
        let method_arguments = params_as_args(method_decls);
        let mut environment = ConstraintEnvironment::declared(&struct_decls, &struct_arguments);
        environment.bind_declared(method_decls, &method_arguments);
        constraints
            .iter()
            .filter_map(
                |constraint| match self.constraint_verdict(constraint, &environment) {
                    Ok(ConstraintVerdict::Residual(proposition)) => Some(conjuncts(&proposition)),
                    _ => None,
                },
            )
            .flatten()
            .collect()
    }

    /// The conformance facts a compiled, bound `where` clause guarantees
    /// inside its declaration's body, each the atom upstream records: a
    /// `conforms_to` or `IsTrivially*` over a type parameter, or a pack's
    /// `conforms_to(Ts.values, Trait)`. A disjunction, negation, comparison,
    /// or other pack predicate refines no parameter.
    pub(super) fn guaranteed_facts(
        &self,
        constraint: &GenericConstraint,
        facts: &mut Vec<ParamExpr>,
    ) {
        let context = &self.param_context;
        let shape = |param: &ParamRef| {
            let ty = type_parameter_handle(self.ctx, param, Vec::new());
            self.held_type(ty).ok().map(|ty| context.type_shape(ty))
        };
        match constraint {
            GenericConstraint::WithMessage(condition, _)
            | GenericConstraint::Located(condition, _) => {
                self.guaranteed_facts(condition, facts);
            }
            GenericConstraint::And(left, right) => {
                self.guaranteed_facts(left, facts);
                self.guaranteed_facts(right, facts);
            }
            // `conforms_to(Ts.values, Trait)` and `Ts.all_conforms_to[Trait]()`
            // guarantee the trait of every element of the pack.
            GenericConstraint::Conforms {
                operand,
                trait_name,
            } if let Some(param) = operand.binder() => {
                facts.extend(if param.name.starts_with('*') {
                    Some(context.pack_query(
                        &self.type_pack_reference(param, &[], None),
                        mojito_types::param_expr::PackQuery::Conforms(trait_name.clone()),
                    ))
                } else {
                    shape(param).and_then(|shape| context.conforms(&shape, trait_name).ok())
                });
            }
            GenericConstraint::Trivial(kind, ConstraintOperand::Param(param)) => {
                facts.extend(shape(param).and_then(|shape| context.trivial(*kind, &shape).ok()));
            }
            _ => {}
        }
    }

    /// Open one assumption level holding `level`'s propositions. Every
    /// push is paired with a [`Self::pop_assumptions`].
    pub(super) fn push_assumptions(&self, mut level: Vec<ParamExpr>) {
        let mut seen = HashSet::new();
        level.retain(|proposition| seen.insert(proposition.clone()));
        self.assumptions.borrow_mut().push(level);
    }

    pub(super) fn pop_assumptions(&self) {
        self.assumptions.borrow_mut().pop();
    }

    /// Open one assumption level holding what the compile-time condition
    /// `cond` makes known below it, as a `comptime if` arm and the rest of a
    /// `comptime assert`'s block both know it (the pin's "introducing
    /// knowledge"): see [`Self::assume_arm`]. The caller pops the level.
    pub(super) fn assume_condition(
        &self,
        cond: &Expr,
        condition: &CompiledCondition,
    ) -> Result<(), TypeError> {
        self.assume_arm(Some((cond, condition)), &[])
    }

    /// Open one assumption level for an arm of a compile-time chain, as
    /// upstream's `buildBranchAssumption` builds it: what the arm's own
    /// condition makes known, when it has one, and what the failure of each
    /// earlier arm's condition in `failed` makes known, so an `else` arm
    /// knows that every condition failed. A condition makes known its
    /// `Bool` parameter value ([`branch_assumption`]), the conformances its
    /// `conforms_to` atoms under `and` prove, and each conjunct of its
    /// residual proposition (its bound reading, when it closes) over the
    /// binders in scope; a failed one makes known the negation of each.
    /// The caller pops the level.
    pub(super) fn assume_arm(
        &self,
        own: Option<(&Expr, &CompiledCondition)>,
        failed: &[(Expr, CompiledCondition)],
    ) -> Result<(), TypeError> {
        let mut known = Vec::new();
        let arms = own
            .map(|(cond, condition)| (cond, condition, true))
            .into_iter()
            .chain(
                failed
                    .iter()
                    .map(|(cond, condition)| (cond, condition, false)),
            );
        for (cond, condition, holds) in arms {
            known.extend(self.branch_assumption(&condition.value, holds)?);
            known.extend(self.conformance_arm_assumptions(cond, holds)?);
            if let Some(proposition) = self.condition_residual(&condition.constraint) {
                let proposition = if holds {
                    proposition
                } else {
                    self.param_context.not(&proposition).map_err(param_error)?
                };
                known.extend(conjuncts(&proposition));
            }
        }
        self.push_assumptions(known);
        Ok(())
    }

    /// Whether the scope's assumptions decide `proposition`, upstream's
    /// `isPropositionImplied`: `Some(true)` when they prove it,
    /// `Some(false)` when they prove its negation (upstream's
    /// `isPropositionPrecluded`), `None` when they decide neither.
    pub(super) fn implied(&self, proposition: &ParamExpr) -> Option<bool> {
        if let Some(value) = proposition.as_bool() {
            return Some(value);
        }
        if self.assumptions_prove(proposition) {
            return Some(true);
        }
        let negated = self.param_context.not(proposition).ok()?;
        self.assumptions_prove(&negated).then_some(false)
    }

    /// The arm the scope's assumptions select of the conditional type
    /// `ty` (`A if c else B`), upstream's `selectCondTypeArm`: each
    /// conditional whose condition they decide steps into its arm, through
    /// nested conditionals, stopping at the first they do not decide.
    /// `None` when they select nothing.
    pub(super) fn select_conditional_arm(&self, ty: AstType) -> Option<AstType> {
        let mut selected = None;
        while let Some((condition, then_ty, else_ty)) =
            selected.unwrap_or(ty).conditional_parts(self.ctx)
        {
            let holds = self.implied(&self.seam.param(condition).ok()?)?;
            selected = Some(if holds { then_ty } else { else_ty });
        }
        selected
    }

    /// Whether the enclosing scopes' assumptions prove a residual
    /// proposition ([`entailed_by`]).
    pub(super) fn assumptions_prove(&self, proposition: &ParamExpr) -> bool {
        let assumptions = self.assumptions.borrow();
        let known: Vec<&ParamExpr> = assumptions.iter().flatten().collect();
        entailed_by(&known, proposition)
    }

    /// The residual proposition `constraint` states with every binder in
    /// scope standing for itself — the enclosing struct's, then each open
    /// parameter scope's — as a declaration's own `where` clause is read
    /// inside its body. A verdict the binders decide states nothing to
    /// assume.
    fn condition_residual(&self, constraint: &GenericConstraint) -> Option<ParamExpr> {
        let declared = |expression: &ParamExpr| match expression.kind() {
            mojito_types::param_expr::ParamKind::DeclRef(reference) => Some(reference.id.clone()),
            _ => None,
        };
        let scopes = self.param_scopes.borrow();
        let types = scopes
            .types
            .iter()
            .flat_map(HashMap::values)
            .filter_map(|ty| {
                let binder = self.type_binder(ty.handle())?;
                Some((binder.id, TyArg::Ty(ty.ty().clone())))
            });
        let values = scopes
            .values
            .iter()
            .flat_map(HashMap::values)
            .filter_map(|value| declared(value).map(|id| (id, TyArg::expr(value.clone()))));
        let arguments: Vec<(ParamId, TyArg)> = self
            .self_decls
            .iter()
            .map(|decl| (decl.id().clone(), decl.own_argument()))
            .chain(types)
            .chain(values)
            .collect();
        drop(scopes);
        let mut environment = ConstraintEnvironment::default();
        environment.bound.extend(
            arguments
                .iter()
                .map(|(id, argument)| (id.clone(), argument)),
        );
        match self.constraint_verdict(constraint, &environment) {
            Ok(ConstraintVerdict::Residual(proposition)) => Some(proposition),
            _ => None,
        }
    }

    /// The propositions a compile-time condition whose `Bool` parameter
    /// value is `value` makes known where it `holds` (or, where it does
    /// not, its negation), upstream's `buildBranchAssumption`: a
    /// short-circuit `x and y` (a `Cond` selecting `y` where `x` holds,
    /// else `x`) is first its `&` (`deShortCircuitCond`), and a closed
    /// value states nothing.
    fn branch_assumption(
        &self,
        value: &ParamExpr,
        holds: bool,
    ) -> Result<Vec<ParamExpr>, TypeError> {
        if value.as_bool().is_some() {
            return Ok(Vec::new());
        }
        let value = self.de_short_circuit(value)?;
        let value = if holds {
            value
        } else {
            self.param_context.not(&value).map_err(param_error)?
        };
        Ok(conjuncts(&value))
    }

    /// A short-circuit condition as the connective it folded from, as
    /// upstream's `deShortCircuitCond` reads it: `x and y` (`POC::Cond [x,
    /// y, x]`) is `y & x` and `x or y` (`POC::Cond [x, x, y]`) is `x | y`,
    /// each arm rewritten again. Any other value is unchanged.
    fn de_short_circuit(&self, value: &ParamExpr) -> Result<ParamExpr, TypeError> {
        let mojito_types::param_expr::ParamKind::Op {
            op: ParamOp::Cond,
            operands,
        } = value.kind()
        else {
            return Ok(value.clone());
        };
        let [condition, then_value, else_value] = operands.as_slice() else {
            return Ok(value.clone());
        };
        let connective = if condition == else_value {
            InfixOp::And
        } else if condition == then_value {
            InfixOp::Or
        } else {
            return Ok(value.clone());
        };
        let then_value = self.de_short_circuit(then_value)?;
        let else_value = self.de_short_circuit(else_value)?;
        self.param_context
            .infix(connective, &then_value, &else_value)
            .map_err(param_error)
    }

    /// Require `constraint` at one application. Proven passes and Disproven
    /// is the violated constraint. A residual is neither, and the pinned Mojo
    /// requires a proof even under symbolic arguments
    /// (`assets/type_error/param_expr_where_residual.mojo`): it passes only
    /// when the enclosing declaration's own `where` assumes the same
    /// proposition, and is otherwise reported as lacking evidence, never as
    /// false.
    pub(super) fn validate_constraint_in_environment(
        &self,
        name: &str,
        constraint: &GenericConstraint,
        environment: &ConstraintEnvironment<'_>,
    ) -> Result<(), TypeError> {
        let reason = match self.constraint_verdict(constraint, environment)? {
            ConstraintVerdict::Proven => return Ok(()),
            ConstraintVerdict::Residual(proposition) if self.assumptions_prove(&proposition) => {
                return Ok(());
            }
            ConstraintVerdict::Residual(_) => {
                format!("{LACKING_EVIDENCE}cannot prove constraint '{constraint}'")
            }
            ConstraintVerdict::Disproven => match constraint.condition_and_message() {
                (_, Some(message)) => format!("constraint failed: {message}"),
                (violated, None) => super::generics::violated_constraint_reason(violated),
            },
        };
        Err(TypeError::BadCall {
            func: name.to_string(),
            reason,
        })
    }

    /// Instantiate the constrained constant `name` where a body reads it,
    /// as upstream converts a generator type `__generator_type Int where
    /// (...)` to its result: every clause must be proven here. A clause
    /// that is false or that the read cannot decide rejects the read; an
    /// unread constant is never checked. A name naming no constrained
    /// constant reads as itself.
    pub(super) fn instantiate_constrained_constant(&self, name: &str) -> Result<(), TypeError> {
        let clauses = match self.binding_scope(name) {
            Some(0) => self.constrained_module_constants.get(name),
            Some(_) => self
                .lookup_owner(name)
                .and_then(|owner| self.constrained_local_constants.get(&owner)),
            None => None,
        };
        for clause in clauses.into_iter().flatten() {
            let constraint = self.compile_where_clause(clause)?;
            let (condition, _) = constraint.condition_and_message();
            let residual =
                match self.constraint_verdict(&constraint, &ConstraintEnvironment::default())? {
                    ConstraintVerdict::Proven => continue,
                    ConstraintVerdict::Residual(proposition)
                        if self.assumptions_prove(&proposition) =>
                    {
                        continue;
                    }
                    ConstraintVerdict::Residual(_) => format!("({condition})"),
                    ConstraintVerdict::Disproven => "False".to_string(),
                };
            let expected = self.lookup(name).map_or_else(
                || name.to_string(),
                |ty| ty.display(self.printer()).to_string(),
            );
            return Err(TypeError::GeneratorConversion {
                found: format!("__generator_type {expected} where {residual}"),
                expected,
            });
        }
        Ok(())
    }

    /// Validate a constraint on a declaration with no generic argument list,
    /// such as a non-generic `comptime` constant. Parameterized declarations
    /// attach the same constraint to their final [`ParamDecl`] instead so it is
    /// evaluated against each concrete application. A closed declaration has
    /// no later instantiation, so its verdict must be concrete.
    pub(super) fn validate_declaration_constraint(
        &self,
        name: &str,
        constraint: &GenericConstraint,
    ) -> Result<(), TypeError> {
        self.validate_constraint_in_environment(name, constraint, &ConstraintEnvironment::default())
    }

    /// Whether `constraint` is proven under `environment`. A residual is not
    /// a proof, and neither is its negation: a consumer that must choose
    /// (an overload, a conditional conformance) does not choose on it.
    pub(super) fn eval_generic_constraint(
        &self,
        constraint: &GenericConstraint,
        environment: &ConstraintEnvironment<'_>,
    ) -> bool {
        self.constraint_verdict(constraint, environment)
            .is_ok_and(|verdict| verdict.is_proven())
    }

    /// The three-valued verdict of `constraint` under `environment`.
    pub(super) fn constraint_verdict(
        &self,
        constraint: &GenericConstraint,
        environment: &ConstraintEnvironment<'_>,
    ) -> Result<ConstraintVerdict, TypeError> {
        self.constraint_proposition(constraint, environment)
            .map(ConstraintVerdict::from)
            .map_err(param_error)
    }

    /// Lower `constraint` to its Bool proposition under `environment`. Every
    /// leaf the bindings decide is a constant; a leaf over a residual value is
    /// its canonical expression; a leaf whose parameter has no binding is an
    /// unknown proposition. The connectives are the context's, so there is one
    /// three-valued `and`/`or`/`not`.
    fn constraint_proposition(
        &self,
        constraint: &GenericConstraint,
        environment: &ConstraintEnvironment<'_>,
    ) -> Result<ParamExpr, ParamError> {
        use GenericConstraint::{
            And, Bool, Conforms, Eq, Ge, Gt, Le, Located, Lt, Ne, Not, Or, PackContains,
            PackPredicate, Trivial, WithMessage,
        };
        let context = &self.param_context;
        let unknown = || context.hole(HoleKind::Unknown, MetaTy::bool());
        // A parameter bound to the wrong kind of argument decides the leaf
        // false; only a parameter with no binding at all is unknown.
        // A pack bound to another declaration's pack that is still a
        // parameter (`Tuple[*Self.Ts]`): its elements are that pack's.
        let forwarded = |param: &ParamRef| match environment.get(param) {
            Some(TyArg::Ty(pack)) => {
                Some(self.asked(pack)).filter(|pack| pack.is_pack_spread(self.ctx))
            }
            _ => None,
        };
        // A pack query's operand is a pack binder, or an inlined query's
        // bound element list.
        let pack = |operand: &ConstraintOperand, holds: &dyn Fn(&[Ty]) -> bool| match operand {
            ConstraintOperand::Param(param) => match (
                bound_pack_types(environment, param),
                environment.get(param).is_some(),
            ) {
                (Some(types), _) => context.boolean(holds(&types)),
                (None, true) if forwarded(param).is_some() => unknown(),
                (None, true) => context.boolean(false),
                (None, false) => unknown(),
            },
            operand => match self.constraint_value(operand, environment) {
                Some(list @ TyArg::Val(_)) if let Some(types) = list.type_list_elements() => {
                    context.boolean(holds(&types))
                }
                Some(list @ TyArg::Val(_))
                    if list.as_residual().is_none() || list.as_type_value().is_some() =>
                {
                    context.boolean(false)
                }
                Some(TyArg::Ty(_) | TyArg::Origin(..)) => context.boolean(false),
                Some(TyArg::Val(_)) | None => unknown(),
            },
        };
        Ok(match constraint {
            WithMessage(condition, _) | Located(condition, _) => {
                self.constraint_proposition(condition, environment)?
            }
            Bool(value) => context.boolean(*value),
            Not(value) => context.not(&self.constraint_proposition(value, environment)?)?,
            And(left, right) => context.op(
                ParamOp::BoolAnd,
                &[
                    self.constraint_proposition(left, environment)?,
                    self.constraint_proposition(right, environment)?,
                ],
            )?,
            Or(left, right) => context.op(
                ParamOp::BoolOr,
                &[
                    self.constraint_proposition(left, environment)?,
                    self.constraint_proposition(right, environment)?,
                ],
            )?,
            // Every element of a forwarded pack conforms when that pack's
            // bound or an enclosing `where` guarantees the trait; otherwise
            // nothing is known of them.
            Conforms {
                operand: ConstraintOperand::Values(list),
                trait_name,
            } => match list.as_ref() {
                ConstraintOperand::Param(param)
                    if forwarded(param).is_some_and(|pack| self.conforms_to(pack, trait_name)) =>
                {
                    context.boolean(true)
                }
                list => pack(list, &|types| {
                    types
                        .iter()
                        .all(|ty| self.conforms_to(self.asked(ty), trait_name))
                }),
            },
            Conforms {
                operand,
                trait_name,
            } => match self.constraint_value(operand, environment) {
                // An unknown answer stays the `conforms_to` proposition, as
                // upstream's fold leaves an un-foldable conformance attribute.
                Some(TyArg::Ty(ty)) => {
                    let ty = self.asked(&ty);
                    match self.conformance(ty, trait_name) {
                        Conformance::Unknown => match self.conformance_subject(ty) {
                            Some(subject) => context.conforms(&subject, trait_name)?,
                            None => context.boolean(false),
                        },
                        answer => context.boolean(answer.is_proven()),
                    }
                }
                Some(TyArg::Val(_) | TyArg::Origin(..)) => context.boolean(false),
                None => unknown(),
            },
            Trivial(kind, operand) => match self.constraint_value(operand, environment) {
                Some(TyArg::Ty(ty)) => {
                    let ty = self.asked(&ty);
                    let archetype = ty.isa::<ParamType>(self.ctx) && !ty.is_self_type(self.ctx);
                    if self.is_trivially(*kind, ty) {
                        context.boolean(true)
                    } else if archetype && let Some(subject) = self.conformance_subject(ty) {
                        // An archetype's triviality is unknown: its proposition.
                        context.trivial(*kind, &subject)?
                    } else {
                        context.boolean(false)
                    }
                }
                Some(_) => context.boolean(false),
                None => unknown(),
            },
            PackPredicate {
                operand,
                predicate,
                all,
            } => pack(operand, &|types| {
                let mut holds = types
                    .iter()
                    .map(|ty| self.eval_pack_predicate(predicate, ty));
                if *all {
                    holds.all(|held| held)
                } else {
                    holds.any(|held| held)
                }
            }),
            PackContains { operand, element } => {
                match self.constraint_value(element, environment) {
                    Some(TyArg::Ty(needle)) => pack(operand, &|types| types.contains(&needle)),
                    Some(_) => context.boolean(false),
                    None => unknown(),
                }
            }
            Eq(left, right) | Ne(left, right) => {
                let equal = match (
                    self.constraint_value(left, environment),
                    self.constraint_value(right, environment),
                ) {
                    // A type over an open binder, a type argument or a type
                    // node, is the same type as another only at the
                    // instance, as upstream folds its type `eq` once both
                    // sides are concrete.
                    (Some(ref left), Some(ref right))
                        if let (Some(left), Some(right)) =
                            (argument_type(left), argument_type(right))
                            && [left, right]
                                .into_iter()
                                .any(|ty| self.asked(ty).is_symbolic(self.ctx)) =>
                    {
                        context.identical(
                            &context.type_shape(left.clone()),
                            &context.type_shape(right.clone()),
                        )
                    }
                    (Some(left), Some(right)) if residual_values(&left, &right) => context.infix(
                        InfixOp::Eq,
                        &argument_binding(&left)?,
                        &argument_binding(&right)?,
                    )?,
                    (Some(left), Some(right)) => context.boolean(ty_args_equal(&left, &right)),
                    _ => unknown(),
                };
                if matches!(constraint, Ne(..)) {
                    context.not(&equal)?
                } else {
                    equal
                }
            }
            Lt(left, right) | Le(left, right) | Gt(left, right) | Ge(left, right) => {
                let op = match constraint {
                    Lt(..) => InfixOp::Lt,
                    Le(..) => InfixOp::Le,
                    Gt(..) => InfixOp::Gt,
                    _ => InfixOp::Ge,
                };
                match (
                    self.constraint_value(left, environment),
                    self.constraint_value(right, environment),
                ) {
                    (Some(left), Some(right)) if residual_values(&left, &right) => {
                        context.infix(op, &argument_binding(&left)?, &argument_binding(&right)?)?
                    }
                    (Some(ref left), Some(ref right))
                        if let (Some(left), Some(right)) = (left.as_value(), right.as_value()) =>
                    {
                        context.boolean(comparison_holds(op, left, right).unwrap_or(false))
                    }
                    (Some(_), Some(_)) => context.boolean(false),
                    _ => unknown(),
                }
            }
        })
    }

    pub(super) fn constraint_value(
        &self,
        operand: &ConstraintOperand,
        environment: &ConstraintEnvironment<'_>,
    ) -> Option<TyArg> {
        match operand {
            ConstraintOperand::Param(param) => environment.get(param).cloned(),
            ConstraintOperand::Value(value) => Some(TyArg::value(value.clone())),
            // A type over the clause's binders is the type at their
            // arguments (`Scalar[dtype]` at `dtype = DType.int` is `Int`),
            // with its member reads on a now-concrete subject closed
            // (`T.IteratorType[ao].Element` at `T = C` is `C`'s element).
            ConstraintOperand::Type(ty) => {
                let ty = mojito_types::types::substitute_origin_params(
                    ty,
                    &environment.origin_bindings(),
                );
                let replaced = mojito_types::types::replace_parameters(
                    &self.param_context,
                    &ty,
                    &Self::constraint_bindings(environment),
                    0,
                )
                .unwrap_or(ty);
                Some(TyArg::Ty(self.resolve_assoc_ty(&replaced)))
            }
            ConstraintOperand::PackLength(list) => self
                .constraint_value(list, environment)?
                .type_list_elements()
                .map(|types| TyArg::value(CtValue::Int(types.len() as i64))),
            ConstraintOperand::Values(list) => self.constraint_value(list, environment),
            // Replacement binds the application's values and re-folds; what
            // stays symbolic is returned residual.
            ConstraintOperand::Expr(expression) => {
                let context = &self.param_context;
                let bindings = Self::constraint_bindings(environment);
                // As for a type argument, an opaque atom stays unfolded: the
                // pin finds no evidence for `n // -2 == -4` even at `n = 7`
                // (`assets/type_error/param_expr_where_unfolded_atom.mojo`).
                // A builtin call the clause recorded before its callee's
                // body folded folds now, as upstream folds it where built;
                // an operator atom inside any other operand stays unfolded.
                context.replace(expression, &bindings).ok().map(|replaced| {
                    let answered = match replaced.kind() {
                        mojito_types::param_expr::ParamKind::Apply { function, args } => {
                            self.builtin_application_value(function, args)
                        }
                        _ => None,
                    };
                    // A type operand is a type argument, as upstream's type
                    // `eq` compares two types.
                    match replaced.as_type() {
                        Some(ty) => TyArg::Ty(ty.clone()),
                        None => answered.map_or_else(|| TyArg::expr(replaced), TyArg::value),
                    }
                })
            }
        }
    }

    /// The replacement bindings of a constraint's environment: each bound
    /// value binder's constant, by identity or, for an erased binder, by
    /// name, and each bound type binder's type.
    fn constraint_bindings(
        environment: &ConstraintEnvironment<'_>,
    ) -> mojito_types::param_expr::ParamBindings {
        let mut bindings = mojito_types::param_expr::ParamBindings::new();
        for (id, argument) in &environment.bound {
            match argument {
                TyArg::Val(_) => {
                    if let Some(value) = argument.value_expr() {
                        match id.owner.strip_prefix(UNBOUND_BINDER_PREFIX) {
                            Some(erased) => bindings.bind_name(erased, value),
                            None => bindings.bind(id.clone(), value),
                        }
                    }
                }
                TyArg::Ty(ty) => bindings.bind_type(id.clone(), ty.clone()),
                TyArg::Origin(..) => {}
            }
        }
        bindings
    }

    /// Evaluate a `TypeList` per-element predicate against one concrete
    /// element type.
    fn eval_pack_predicate(
        &self,
        predicate: &mojito_types::types::PackPredicateRef,
        ty: &Ty,
    ) -> bool {
        match predicate {
            mojito_types::types::PackPredicateRef::Trivial(kind) => {
                self.is_trivially(*kind, self.asked(ty))
            }
            mojito_types::types::PackPredicateRef::Alias(name) => {
                let Some((decls, template)) = self.predicate_alias(name) else {
                    return false;
                };
                let [only] = decls else {
                    return false;
                };
                let bindings =
                    HashMap::from([(only.id().clone(), ConstraintOperand::Type(ty.clone()))]);
                let template = template.clone();
                self.substitute_predicate(&template, &bindings)
                    .is_ok_and(|constraint| {
                        self.eval_generic_constraint(&constraint, &ConstraintEnvironment::default())
                    })
            }
        }
    }

    /// The type parameters of the open scopes, each the type its binder
    /// denotes.
    fn open_type_binders(&self) -> Vec<(ParamRef, Ty)> {
        self.param_scopes
            .borrow()
            .types
            .iter()
            .rev()
            .flat_map(HashMap::values)
            .filter_map(|ty| Some((self.type_binder(ty.handle())?, ty.ty().clone())))
            .collect()
    }

    /// The type the type parameter `binder` denotes, found by its
    /// declaration among the open scopes' parameters and then the enclosing
    /// struct's, which `Self` binds.
    pub(super) fn binder_type(&self, binder: &ParamRef) -> Option<Ty> {
        self.in_scope_type_binders()
            .into_iter()
            .find(|(id, _)| *id == binder.id)
            .map(|(_, ty)| ty)
    }

    /// Every type parameter in scope, each the type its binder denotes: the
    /// open scopes' parameters, innermost first, and then the enclosing
    /// struct's, as `Self` binds them.
    fn in_scope_type_binders(&self) -> Vec<(ParamId, Ty)> {
        let mut binders: Vec<(ParamId, Ty)> = self
            .open_type_binders()
            .into_iter()
            .map(|(binder, ty)| (binder.id, ty))
            .collect();
        for (index, decl) in self.self_decls.iter().enumerate() {
            if !binders.iter().any(|(id, _)| id == decl.id())
                && let Some(ty) = self.self_type_parameter(index)
            {
                binders.push((decl.id().clone(), ty));
            }
        }
        binders
    }

    /// The binder of the type parameter a bare name denotes in the open
    /// scopes, if any.
    fn type_binder_in_scope(&self, name: &str) -> Option<ParamRef> {
        self.type_binder(self.asked(&self.lookup_tparam(name)?))
    }

    /// The enclosing struct's binder `Self.<name>` names.
    fn self_binder(&self, name: &str) -> ParamRef {
        mojito_types::types::bind_reference(&ParamRef::unbound(name), &[&self.self_decls])
    }

    /// The binder a bare name denotes in the open parameter scopes,
    /// innermost first: a type parameter, a value parameter, or a pack.
    fn binder_in_scope(&self, name: &str) -> Option<ParamId> {
        let spelling = name.trim_start_matches('*');
        let declared = |expression: &ParamExpr| match expression.kind() {
            mojito_types::param_expr::ParamKind::DeclRef(reference) => Some(reference.id.clone()),
            _ => None,
        };
        let scopes = self.param_scopes.borrow();
        (0..scopes.types.len()).rev().find_map(|level| {
            let types = &scopes.types[level];
            types
                .get(spelling)
                .or_else(|| types.get(&format!("*{spelling}")))
                .and_then(|ty| Some(self.type_binder(ty.handle())?.id))
                .or_else(|| scopes.values.get(level)?.get(spelling).and_then(declared))
                .or_else(|| scopes.packs.get(level)?.get(spelling).and_then(declared))
        })
    }

    /// Whether a bare name denotes a variadic pack in the open parameter
    /// scopes, innermost first, as [`Self::binder_in_scope`] resolves it.
    fn names_a_pack_in_scope(&self, name: &str) -> bool {
        let spelling = name.trim_start_matches('*');
        let scopes = self.param_scopes.borrow();
        (0..scopes.types.len()).rev().find_map(|level| {
            if scopes.types[level].contains_key(&format!("*{spelling}"))
                || scopes
                    .packs
                    .get(level)
                    .is_some_and(|packs| packs.contains_key(spelling))
            {
                Some(true)
            } else {
                let declared = scopes.types[level].contains_key(spelling)
                    || scopes
                        .values
                        .get(level)
                        .is_some_and(|values| values.contains_key(spelling));
                declared.then_some(false)
            }
        }) == Some(true)
    }

    /// One proposition of [`Self::compile_condition`]: its connectives
    /// recursed into, and a pack conformance over a pack `decls` declares
    /// compiled against that pack's list binder.
    fn compile_declaration_proposition(
        &self,
        decls: &[ParamDecl],
        expr: &Expr,
    ) -> Result<GenericConstraint, TypeError> {
        Ok(match &expr.kind {
            ExprKind::Prefix(PrefixOp::Not, value) => GenericConstraint::Not(Box::new(
                self.compile_declaration_proposition(decls, value)?,
            )),
            ExprKind::Infix(InfixOp::And, left, right) => GenericConstraint::And(
                Box::new(self.compile_declaration_proposition(decls, left)?),
                Box::new(self.compile_declaration_proposition(decls, right)?),
            ),
            ExprKind::Infix(InfixOp::Or, left, right) => GenericConstraint::Or(
                Box::new(self.compile_declaration_proposition(decls, left)?),
                Box::new(self.compile_declaration_proposition(decls, right)?),
            ),
            _ => match pack_conformance_atom(expr) {
                Some((pack, trait_name))
                    if let Some(list) = ParamDecl::type_pack_list(decls, pack) =>
                {
                    self.check_trait_name(trait_name)?;
                    GenericConstraint::conforms(
                        ConstraintOperand::Values(Box::new(ConstraintOperand::Param(ParamRef {
                            id: list.id().clone(),
                            name: pack.into(),
                        }))),
                        trait_name,
                    )
                }
                _ => self.compile_generic_constraint(expr)?,
            },
        })
    }

    /// [`Self::reject_unbound_dependence`] of a member read whose base
    /// `object` is a bare parameterized struct, read as its generator.
    fn reject_generator_dependence(
        &self,
        object: &Expr,
        field: &str,
        value: &ParamExpr,
    ) -> Result<(), TypeError> {
        match &object.kind {
            ExprKind::Identifier(name) if self.unbound_generator(name).is_some() => {
                self.reject_unbound_dependence(name, field, &TyArg::expr(value.clone()))
            }
            _ => Ok(()),
        }
    }

    /// The value member `field` of `subject`: a struct's at its arguments,
    /// or the member read through a type parameter's bound. `None` when
    /// `subject` declares no such value.
    /// `ty` with every argument-free member read whose subject `subject_of`
    /// maps to a type answered by that type's value member; `ty` as it was
    /// when an answer fails to rebuild.
    fn answer_member_reads(&self, ty: &Ty, subject_of: impl Fn(&ParamExpr) -> Option<Ty>) -> Ty {
        struct Answer<'a, F> {
            checker: &'a Checker<'a>,
            subject_of: F,
        }

        impl<F: Fn(&ParamExpr) -> Option<Ty>> mojito_types::types::TyRewrite for Answer<'_, F> {
            fn expr(
                &mut self,
                expr: &ParamExpr,
            ) -> Result<ParamExpr, mojito_types::param_expr::ParamError> {
                self.checker
                    .param_context
                    .answer_type_members(expr, &mut |shape, name, args| {
                        Ok((self.subject_of)(shape).and_then(|subject| {
                            self.checker.subject_value_member(&subject, name, args)
                        }))
                    })
            }
        }

        let mut answer = Answer {
            checker: self,
            subject_of,
        };
        mojito_types::types::rewrite_ty(ty, &mut answer).unwrap_or_else(|_| ty.clone())
    }

    /// The value member `field` of `subject` read at `args`: a member
    /// without arguments as it stands, a parameterized member as its
    /// generator bound to `args` (upstream's `#kgen.bind_params`), which a
    /// concrete struct's closed member folds. Through a type parameter the
    /// read stays, now on the substituted subject.
    fn subject_value_member(
        &self,
        subject: &Ty,
        field: &str,
        args: &[ParamExpr],
    ) -> Option<ParamExpr> {
        if !args.is_empty() {
            let generator = self.subject_generator_member(subject, field)?;
            let args: Vec<_> = args.iter().cloned().map(Some).collect();
            return self.param_context.bind_params(&generator, &args).ok();
        }
        let asked = self.asked(subject);
        if asked.type_binder(self.ctx).is_some() {
            let ty = self.lookup_trait_assoc_value_ty(&self.refined_bound(asked)?, field)?;
            return Some(self.param_context.type_member(
                &self.param_context.type_shape(subject.clone()),
                field,
                &[],
                mojito_types::param_expr::MetaTy::value(ty),
            ));
        }
        let (name, arguments) = self.non_simd_application(asked)?;
        self.struct_value_member(self.structs.get(&name)?, &arguments, field)?
            .ok()
    }

    /// The parameterized value member `field` of `subject` read unapplied:
    /// a type parameter's bound generator requirement, or a struct's
    /// member as the generator constant it declares at the struct's
    /// arguments, which a complete binding folds even over arguments still
    /// symbolic (`Self.k` at the conformer's own binders).
    fn subject_generator_member(&self, subject: &Ty, field: &str) -> Option<ParamExpr> {
        let asked = self.asked(subject);
        if asked.type_binder(self.ctx).is_some() {
            let ty = self
                .lookup_trait_assoc_value_ty(&self.refined_bound(asked)?, field)
                .filter(|ty| self.asked(ty).value_generator(self.ctx).is_some())?;
            return Some(self.param_context.type_member(
                &self.param_context.type_shape(subject.clone()),
                field,
                &[],
                mojito_types::param_expr::MetaTy::value(ty),
            ));
        }
        let (name, arguments) = self.non_simd_application(asked)?;
        let generator = self
            .struct_member_generator(self.structs.get(&name)?, &arguments, field)?
            .ok()?;
        self.param_context
            .constant(CtValue::Generator(Box::new(generator)))
            .ok()
    }

    /// The declared type of the value requirement `field` of the trait
    /// whose scope is being checked, which its own `Self` reads.
    fn trait_self_value_ty(&self, field: &str) -> Option<Ty> {
        match self.trait_self_comptime.last()?.get(field)? {
            CtMemberReq::Value(ty) => Some(ty.ty().clone()),
            CtMemberReq::Type { .. } => None,
        }
    }

    /// The type `object` names as the subject of a member read: `Self`, a
    /// type parameter (`T`, `Self.T`), a struct application (`A`, `B[4]`),
    /// or a bare parameterized struct's generator (`S`). A run-time binding
    /// is its type's subject, as upstream reads a value's parameter or
    /// `comptime` member (`x.dtype`, `x.length`) through `type_of(x)`, never
    /// through the value; a field path (`h.w.n`) stays a dynamic value.
    pub(super) fn member_subject(&self, object: &Expr) -> Option<Ty> {
        match &object.kind {
            ExprKind::Identifier(name) if name == "Self" => self.self_type().cloned(),
            ExprKind::Identifier(name) if let Some(ty) = self.origin_binder_subject(name) => {
                Some(ty)
            }
            ExprKind::Identifier(name) if self.binds(name) => self
                .probe(|| self.infer(object))
                .and_then(|ty| self.held_type(ty))
                .ok(),
            ExprKind::Identifier(name) if let Some(parameter) = self.lookup_tparam(name) => {
                Some(parameter)
            }
            ExprKind::Identifier(name) if let Some(generator) = self.unbound_generator(name) => {
                Some(generator)
            }
            // An origin binder (`origin` of `comptime E[origin: Origin] =
            // origin._subtree`) is a value of its `Origin` type, whose
            // comptime members it reads.
            ExprKind::Identifier(name)
                if let Some(ty) = self
                    .value_parameter_in_scope(name)
                    .and_then(|parameter| parameter.meta().as_value().cloned())
                    .filter(|ty| {
                        self.asked(ty)
                            .dyn_cast::<StructType>(self.ctx)
                            .is_some_and(|applied| self.is_library_origin(&applied.symbol))
                    }) =>
            {
                Some(ty)
            }
            ExprKind::Member { object, field } if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self") => {
                self.self_param_expr(field)?.as_type().cloned()
            }
            _ => self.member_type_operand(object),
        }
    }

    /// The `Origin` type an in-scope origin binder `name` is a value of, at
    /// the binder itself as the body numbers its origin binders (a method's
    /// past its owner's), so a comptime member read on it
    /// (`base_origin._get_owned_interior[name]`) names that binder. `None`
    /// when `name` is no origin binder typed by `Origin`.
    fn origin_binder_subject(&self, name: &str) -> Option<Ty> {
        let (index, _) = self.enclosing_origin_type_param(name)?;
        let ty = self.lookup(name).or_else(|| {
            self.value_parameter_in_scope(name)
                .and_then(|parameter| parameter.meta().as_value().map(|ty| self.asked(ty)))
        })?;
        let (head, arguments) = self.struct_application(ty)?;
        if !self.is_library_origin(&head) {
            return None;
        }
        let binder =
            mojito_types::origin::Origin::Param(mojito_types::origin::OriginParamId(index));
        let arguments: Vec<_> = arguments
            .into_iter()
            .map(|argument| match argument {
                TyArg::Origin(_, kind) => TyArg::Origin(binder.clone(), kind),
                other => other,
            })
            .collect();
        self.held_type(self.seam.applied(&head, &arguments).ok()?)
            .ok()
    }

    /// A struct's value member at the application's arguments: its binders
    /// replaced, a pack spelled element by element (`Tuple[Int, Bool]`)
    /// binding its list, so a closed application folds (`Self.n + 1` at
    /// `n = 4`). Each `conforms_to`, `IsTrivially*`, or pack proposition the
    /// arguments close is answered, as upstream's elaborator folds the
    /// queries over a concrete type (`IsTriviallyMovable[Self.T]` at
    /// `T = Int`).
    pub(super) fn struct_member_at(
        &self,
        info: &StructInfo,
        arguments: &[TyArg],
        value: &ParamExpr,
    ) -> Result<ParamExpr, TypeError> {
        let context = &self.param_context;
        let mut bindings = mojito_types::param_expr::ParamBindings::new();
        let decls = info.decls();
        let view = info.view_arguments(arguments);
        let declared = mojito_types::types::lone_pack_arguments(&decls, &view);
        self.bind_declared(&mut bindings, &decls, declared.as_deref().unwrap_or(&view))?;
        let value = value.clone();
        context
            .replace(&value, &bindings)
            .and_then(|replaced| context.fold(&replaced))
            .and_then(|folded| {
                context.answer_propositions(&folded, &mut |node| self.closed_proposition(node))
            })
            .map(|folded| {
                context.bind_value_origins(folded, &struct_origin_bindings(info, arguments))
            })
            .map_err(param_error)
    }

    /// The answer to a `conforms_to`, `IsTrivially*`, or pack proposition
    /// whose subject is a closed type or a list of closed types, decided as
    /// the checker decides the spelled query; `None` for an open subject or
    /// any other node.
    fn closed_proposition(&self, node: &ParamExpr) -> Option<bool> {
        use mojito_types::param_expr::PackQuery;
        let is_closed = |ty: &Ty| self.conformance_subject(self.asked(ty)).is_none();
        let closed = |subject: &ParamExpr| subject.as_type().filter(|ty| is_closed(ty)).cloned();
        match node.kind() {
            ParamKind::Trivial { lifecycle, subject } => {
                closed(subject).map(|ty| self.is_trivially(*lifecycle, self.asked(&ty)))
            }
            ParamKind::Conforms {
                subject,
                trait_name,
            } => match self.conformance(self.asked(&closed(subject)?), trait_name) {
                Conformance::Unknown => None,
                answer => Some(answer.is_proven()),
            },
            ParamKind::PackQuery { pack, query } => {
                let types = pack
                    .type_list_elements()
                    .filter(|types| types.iter().all(is_closed))?;
                match query {
                    PackQuery::Conforms(trait_name) => Some(
                        types
                            .iter()
                            .all(|ty| self.conforms_to(self.asked(ty), trait_name)),
                    ),
                    PackQuery::Predicate { predicate, all } => {
                        let mut holds = types
                            .iter()
                            .map(|ty| self.eval_pack_predicate(predicate, ty));
                        Some(if *all {
                            holds.all(|held| held)
                        } else {
                            holds.any(|held| held)
                        })
                    }
                    PackQuery::Contains(element) => {
                        closed(element).map(|needle| types.contains(&needle))
                    }
                    PackQuery::Length | PackQuery::IndexOf(_) => None,
                }
            }
            _ => None,
        }
    }

    /// The argument a struct application `arguments` holds at its value or
    /// origin parameter `field`: upstream's parameter read through a type
    /// or a value (`S[7].n`, `ParameterList[vs.values].values`, `p.origin`),
    /// folded when closed. An origin binder's value is typed at the
    /// instance, so its `Origin[mut=…]` names no struct binder. `None` when
    /// `field` names no value or origin parameter of the struct.
    pub(super) fn struct_parameter_at(
        &self,
        info: &StructInfo,
        arguments: &[TyArg],
        field: &str,
    ) -> Option<Result<ParamExpr, TypeError>> {
        let (decl, argument) =
            ParamDecl::aligned_pairs(info.params.decls(), arguments).find(|(decl, _)| {
                matches!(decl, ParamDecl::Value { .. } | ParamDecl::Origin { .. })
                    && decl.name().trim_start_matches('*') == field
            })?;
        if let TyArg::Origin(origin, ..) = argument {
            let ty = decl.origin_argument_ty(origin)?;
            let ty = self.substitute_at_instance(&ty, info, arguments);
            return Some(Ok(self.param_context.origin(origin.clone(), ty)));
        }
        if !argument.is_value() {
            return None;
        }
        let value = if argument.is_unsolved() {
            self.deferred_mutability_value(info.params.decls(), arguments, decl)
                .map_or_else(|| argument.clone(), TyArg::expr)
        } else {
            argument.clone()
        };
        let context = &self.param_context;
        // A function symbol holds no signature: it is a value of the
        // parameter's declared callable type.
        if let (Some(symbol @ CtValue::FuncSymbol(_)), ParamDecl::Value { ty, .. }) =
            (value.as_value(), decl)
            && !mojito_types::types::is_symbolic(ty)
        {
            return Some(context.constant_as(symbol.clone(), ty).map_err(param_error));
        }
        Some(
            argument_binding(&value)
                .and_then(|value| context.fold(&value))
                .map_err(param_error),
        )
    }

    /// The origin a value's struct type binds at its origin parameter
    /// `field` (`other.origin` in `ImmOrigin(other.origin)`): upstream's
    /// `type_of(other).origin`, read where an origin argument is expected.
    pub(super) fn struct_origin_argument(
        &self,
        object: &Expr,
        field: &str,
    ) -> Option<mojito_types::origin::Origin> {
        let subject = self.member_subject(object)?;
        let applied = self.nominal_struct(self.asked(&subject))?;
        let arguments = self.held_arguments(&applied.args).ok()?;
        let info = self.structs.get(applied.symbol.as_str())?;
        ParamDecl::aligned_pairs(info.params.decls(), &arguments).find_map(|(decl, argument)| {
            match argument {
                TyArg::Origin(origin, ..) if decl.name() == field => Some(origin.clone()),
                _ => None,
            }
        })
    }

    /// Bind each of `decls` to its argument in `arguments` by binder id: a
    /// type binder to its type, a value binder or a type pack to its value.
    pub(super) fn bind_declared(
        &self,
        bindings: &mut mojito_types::param_expr::ParamBindings,
        decls: &[ParamDecl],
        arguments: &[TyArg],
    ) -> Result<(), TypeError> {
        for (decl, argument) in ParamDecl::aligned_pairs(decls, arguments) {
            if let Some(list) = self.forwarded_type_pack(decl, argument) {
                bindings.bind(decl.id().clone(), list);
            }
            match (decl, argument) {
                (ParamDecl::Type { id, .. }, TyArg::Ty(ty)) => {
                    bindings.bind_type(id.clone(), ty.clone());
                }
                (ParamDecl::Value { id, .. } | ParamDecl::Type { id, .. }, TyArg::Val(_)) => {
                    bindings.bind(id.clone(), argument_binding(argument).map_err(param_error)?);
                }
                (ParamDecl::Origin { id, .. }, TyArg::Origin(..)) => {
                    bindings.bind(
                        id.clone(),
                        self.param_context
                            .argument_expr(decl, argument)
                            .map_err(param_error)?,
                    );
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The meta-type of the elements a `TypeList` application `ty` reads:
    /// a type of its closed `Trait` argument ([`MetaTy::Trait`]), as
    /// upstream types `__getitem_param__` `+Self.Trait`, and a plain type
    /// while that argument is open.
    fn type_list_trait(&self, ty: &Ty) -> MetaTy {
        self.type_list_argument(ty, "Trait")
            .map_or(MetaTy::Type, |argument| self.trait_argument_meta(&argument))
    }

    /// The meta-type of a type of the trait `argument` binds: the
    /// composition a closed trait value holds, and a plain type otherwise.
    fn trait_argument_meta(&self, argument: &TyArg) -> MetaTy {
        match argument.as_value() {
            Some(CtValue::Trait(set)) => {
                let composition = TraitType::get(self.ctx, self.canonical_trait_set(set));
                self.held_type(composition)
                    .map_or(MetaTy::Type, MetaTy::Trait)
            }
            _ => MetaTy::Type,
        }
    }

    /// The raw list a construction of `ty` binds when `ty` is a
    /// `TypeList` application: the argument at its `values` parameter.
    fn type_list_construction(&self, ty: &Ty) -> Option<TyArg> {
        self.type_list_argument(ty, "values")
            .filter(TyArg::is_value)
    }

    /// The argument the `TypeList` application `ty` binds at its parameter
    /// `parameter`. `None` for any other type.
    fn type_list_argument(&self, ty: &Ty, parameter: &str) -> Option<TyArg> {
        let (name, mut arguments) = self
            .struct_application(self.asked(ty))
            .filter(|(name, _)| *name == LangItem::TypeList.linked())?;
        let slot = self
            .structs
            .get(&name)?
            .decls()
            .iter()
            .position(|decl| decl.name() == parameter)?;
        (slot < arguments.len()).then(|| arguments.swap_remove(slot))
    }

    /// The struct application `ty` is, any but a `SIMD`'s or a `Pointer`'s:
    /// its struct, and its arguments as the parameter domain reads them.
    fn struct_application(&self, ty: AstType) -> Option<(SymbolRef, Vec<TyArg>)> {
        self.non_simd_application(ty)
            .filter(|_| !ty.is_pointer(self.ctx))
    }

    /// [`Self::struct_application`], a `Pointer`'s included.
    fn non_simd_application(&self, ty: AstType) -> Option<(SymbolRef, Vec<TyArg>)> {
        let applied = ty.non_simd_struct(self.ctx)?;
        let arguments = self.seam.arguments(&applied.args).ok()?;
        Some((SymbolRef::new(applied.symbol.as_str()), arguments))
    }

    /// Reject a comparison the pin's types do not define: a type compared
    /// with a value (`T == 1`, `3 == T`), or a type ordered (`T < Int`). The
    /// comparison calls the operator's method on the type's metatype, which
    /// a parameter's bound does not implement and a struct's metatype does
    /// not convert to; only `==` and `!=` are defined between two types.
    pub(super) fn reject_type_parameter_comparison(
        &self,
        op: InfixOp,
        left: &Expr,
        right: &Expr,
    ) -> Result<(), TypeError> {
        let method = match op {
            InfixOp::Eq => "__eq__",
            InfixOp::Ne => "__ne__",
            InfixOp::Lt => "__lt__",
            InfixOp::Le => "__le__",
            InfixOp::Gt => "__gt__",
            InfixOp::Ge => "__ge__",
            _ => return Ok(()),
        };
        let builds_value = |operand: &Expr| {
            self.build_ct(operand, Recording::Silent)
                .is_ok_and(|built| !built.meta().is_type())
        };
        let left_value = builds_value(left);
        let (left, right) = (
            self.comptime_type_operand(left)?,
            self.comptime_type_operand(right)?,
        );
        let left = match (left, right) {
            (None, None) => return Ok(()),
            (Some(_), Some(_)) if matches!(op, InfixOp::Eq | InfixOp::Ne) => return Ok(()),
            // An operand the builder cannot read is the operand compiler's
            // diagnostic.
            (None, Some(_)) if !left_value => return Ok(()),
            (None, Some(_)) => {
                return Err(TypeError::MatchPattern(format!(
                    "no matching method in call to '{method}'"
                )));
            }
            (Some(left), _) => left,
        };
        let bounds = self.asked(&left).type_binder_bounds(self.ctx);
        Err(TypeError::MatchPattern(bounds.map_or_else(
            || {
                format!(
                    "invalid call to '{method}': value passed to 'self' cannot be converted from \
                     'AnyStruct[{left}]'"
                )
            },
            |bounds| {
                format!(
                    "'{}' does not implement the '{method}' method",
                    bounds.first().map_or("AnyType", String::as_str)
                )
            },
        )))
    }

    /// The meta-type of a `!kgen.string` value.
    fn string_meta(&self) -> Result<MetaTy, TypeError> {
        self.held_type(StringType::get(self.ctx)).map(MetaTy::value)
    }

    /// Whether `storage` is the `!kgen.simd` a value of the scalar `scalar`
    /// stores.
    fn stores(&self, storage: AstType, scalar: &Ty) -> bool {
        self.asked(scalar)
            .simd_storage(self.ctx)
            .is_some_and(|held| held.is_equal_canon(self.ctx, storage))
    }

    /// The leading-dot operand `right` rooted at the struct `left` builds to
    /// (`dtype == .float64`, `Self.address_space == .generic`): it has no type
    /// of its own, so the left operand's dunder types it through its `rhs:
    /// Self`, as the run-time operator check roots it. `None` when `right` is
    /// no leading-dot chain or `left` is no struct value.
    fn rooted_contextual_operand(&self, left: &ParamExpr, right: &Expr) -> Option<Expr> {
        super::inference::contextual_root_span(right)?;
        let root = self.value_type(left)?;
        let root = root.non_pointer_struct(self.ctx)?.symbol.clone();
        Some(super::inference::with_contextual_root(
            right,
            &ExprKind::Identifier(root),
        ))
    }

    /// Whether `value` is a compile-time value whose operators fold as its
    /// struct's dunder calls. A `Bool`'s do not: its compile-time value is the
    /// scalar its storage holds. Nor do a numeric literal's: its value is its
    /// `#pop.int_literal`/`#pop.float_literal` attribute, and every operator
    /// `IntLiteral` and `FloatLiteral` declare is an `@always_inline("builtin")`
    /// body over `pop.int_literal_bin`/`pop.float_literal_bin`, the fold the
    /// shared folder computes over that attribute. A literal construction
    /// ([`Self::literal_construction`]) still applies its dunder.
    fn struct_valued(&self, value: &ParamExpr) -> bool {
        self.value_type(value).is_some_and(|ty| {
            ty.non_pointer_struct(self.ctx).is_some()
                && !ty.is_bool(self.ctx)
                && !ty.is_numeric_literal(self.ctx)
        })
    }

    /// Whether `operand` is a compile-time value of a struct type, whose
    /// comparison is its operator method's.
    fn struct_valued_operand(&self, operand: &ConstraintOperand) -> bool {
        matches!(operand, ConstraintOperand::Expr(value) if self.struct_valued(value))
    }

    /// Whether `value` constructs a numeric literal (`type_of(exp)()` over
    /// `exp: IntLiteral[_]`), which compares through the literal's operator
    /// dunder, as any struct value does.
    fn literal_construction(&self, value: &ParamExpr) -> bool {
        matches!(
            value.kind(),
            ParamKind::Apply { .. } | ParamKind::StructValue { .. }
        ) && self
            .value_type(value)
            .is_some_and(|ty| ty.is_numeric_literal(self.ctx))
    }

    /// Whether `value` is a `SIMD`-typed compile-time value (`Int`, `Int32`,
    /// `Float32`, a vector), whose operators are `SIMD`'s dunders.
    fn simd_valued(&self, value: &ParamExpr) -> bool {
        self.value_type(value)
            .is_some_and(|ty| ty.is_simd(self.ctx))
    }

    /// Whether `value` is a `Bool`, whose operators are its builtin dunders
    /// over its `!kgen.scalar<bool>` storage.
    fn bool_valued(&self, value: &ParamExpr) -> bool {
        self.value_type(value)
            .is_some_and(|ty| ty.is_bool(self.ctx))
    }

    fn is_simd_length_value(&self, value: &ParamExpr) -> bool {
        self.value_type(value)
            .is_some_and(|ty| ty.is_simd_length(self.ctx))
    }

    /// Whether `value` is an `Int`, `UInt`, `Bool`, or `Float64` value: a
    /// width-one vector, whose `_mlir_value` storage is the value itself.
    fn is_scalar_value(&self, value: &ParamExpr) -> bool {
        self.value_type(value)
            .is_some_and(|ty| ty.has_host_scalar_value(self.ctx) || ty.is_bool(self.ctx))
    }

    /// Whether a generator's body names no parameter but its own.
    fn generator_is_closed(&self, generator: &mojito_types::ct::GeneratorValue) -> bool {
        let own: Vec<&ParamId> = generator.params.iter().map(ParamDecl::id).collect();
        let opens = |held: AstType| match held.dyn_cast::<ParamType>(self.ctx).as_deref() {
            Some(ParamType(ParamTypeBody::Binder { binder, .. })) => {
                !own.iter().any(|id| is_declared_by(binder, id))
            }
            held => held.is_some(),
        };
        let mut closed = true;
        generator.body.visit(&mut |node| {
            closed &= match node.kind() {
                ParamKind::DeclRef(reference) => own.contains(&&reference.id),
                ParamKind::IndexRef { .. }
                | ParamKind::Hole { .. }
                | ParamKind::Unsolved
                | ParamKind::PackQuery { .. } => false,
                _ => !node
                    .embedded_types()
                    .into_iter()
                    .any(|ty| self.asked(ty).mentions(self.ctx, &opens)),
            };
        });
        closed
    }

    /// The result type a `#kgen.param.expr<get_env, {}> : T` reads its define
    /// at: `i1` (whether it is defined), `!kgen.string`, or `index`.
    fn get_env_result(&self, result: &str) -> Option<Ty> {
        match result {
            "i1" => Some(Ty::bool()),
            "!kgen.string" => self.held_type(StringType::get(self.ctx)).ok(),
            "index" => Some(Ty::index()),
            _ => None,
        }
    }

    /// A `#lit.struct` field's attribute as a value of the field's type `ty`,
    /// which KGEN parses it at: an attribute with no type of its own, so a
    /// typed one is the pin's parse error. An integer is read at an `index`
    /// field and `true`/`false` at an `i1` one; any other field type is
    /// outside the subset.
    fn lit_struct_field(
        &self,
        value: &str,
        ty: &TableType,
        field: &str,
    ) -> Result<CtValue, TypeError> {
        let mut depth = 0_usize;
        let typed = value.chars().any(|c| {
            match c {
                '<' | '(' | '[' | '{' => depth += 1,
                '>' | ')' | ']' | '}' => depth = depth.saturating_sub(1),
                _ => {}
            }
            c == ':' && depth == 0
        });
        if typed {
            return Err(TypeError::BadCall {
                func: "__mlir_attr".to_string(),
                reason: "invalid MLIR attribute: expected '}'".to_string(),
            });
        }
        let read = if ty.handle().isa::<IndexType>(self.ctx) {
            value.parse().ok().map(CtValue::Index)
        } else if ty.handle().is_i1(self.ctx) {
            value.parse().ok().map(CtValue::Bool)
        } else {
            return Err(TypeError::Unsupported(format!(
                "a '#lit.struct' attribute setting {field} of type {}; only an 'index' or 'i1' \
                 field is read",
                ty.ty()
            )));
        };
        read.ok_or_else(|| TypeError::TypeMismatch {
            expected: ty.ty().to_string(),
            found: format!("'{value}'"),
            context: format!("{field} in a '#lit.struct' attribute"),
        })
    }
}

/// The rejection of a value where only a type is accepted, upstream's
/// "expected a type, not a value".
fn not_a_type(context: &str) -> TypeError {
    TypeError::TypeMismatch {
        expected: "a type".to_string(),
        found: "a value".to_string(),
        context: context.to_string(),
    }
}

/// The conjuncts of a proposition: the operands of a canonical `and`, or the
/// proposition itself.
/// Whether [`Checker::fold_ct_expr`]'s builder records what a read
/// denotes at its span.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Recording {
    Record,
    Silent,
}

/// Where a module constant's compile-time value is recorded; see
/// [`Checker::module_constant_entry`].
enum ModuleConstant<'a> {
    Applied(&'a ParamExpr),
    Int(&'a mojito_common::literal::IntLiteral),
    Value(&'a CtValue),
    Literal(&'a Expr),
}

/// The rejection of a comparison of struct values as a generic
/// proposition ([`Checker::struct_comparison`]).
fn struct_comparison_rejection() -> TypeError {
    TypeError::Unsupported("a comparison of struct values is no generic proposition".to_string())
}

/// The call `receiver.dunder(operand)` the operator `expr` spells, as
/// Mojo's parser spells `a + b` as `a.__add__(b)`. The call the operator's
/// check `bound` is the occurrence itself, so its application reads the
/// contract recorded there; any other is a fresh node.
fn dunder_call(
    expr: &Expr,
    receiver: &Expr,
    dunder: &str,
    operand: Option<&Expr>,
    bound: bool,
) -> Expr {
    let mut call = Expr::new(
        ExprKind::MethodCall {
            object: Box::new(receiver.clone()),
            method: dunder.to_string(),
            args: operand.into_iter().cloned().collect(),
            kwargs: Vec::new(),
        },
        expr.span,
    );
    call.source.clone_from(&expr.source);
    if bound {
        call.syntax_id = expr.syntax_id;
    }
    call
}

/// The `i1` operand of a `Bool(value=i)` or `Bool(i)` construction, the
/// initializer upstream declares over `__mlir_type.i1`, and whether it is
/// passed by keyword.
fn bool_i1_argument<'e>(
    args: &'e [Expr],
    kwargs: &'e [mojito_ast::ast::KwArg],
) -> Option<(&'e Expr, bool)> {
    match (args, kwargs) {
        ([value], []) => Some((value, false)),
        ([], [value]) if value.name == "value" => Some((&value.value, true)),
        _ => None,
    }
}

fn conjuncts(proposition: &ParamExpr) -> Vec<ParamExpr> {
    match proposition.kind() {
        mojito_types::param_expr::ParamKind::Op {
            op: ParamOp::BoolAnd,
            operands,
        } => operands.clone(),
        _ => vec![proposition.clone()],
    }
}

/// Whether the conjuncts `known` prove `goal`, upstream's `entailedBy`:
/// each conjunct of the goal is one of them, a disjunction one of whose
/// disjuncts they prove, or the negation of what would imply a proposition
/// they negate (`not (c or i == j)` proves `i != j`). Canonical node
/// identity is the whole proof of a leaf, and a known disjunction proves
/// only itself: there is no solver behind it.
fn entailed_by(known: &[&ParamExpr], goal: &ParamExpr) -> bool {
    conjuncts(goal).iter().all(|conjunct| {
        known.contains(&conjunct)
            || disjuncts(conjunct)
                .iter()
                .any(|disjunct| entailed_by(known, disjunct))
            || negated_operand(conjunct).is_some_and(|inner| {
                let inner = conjuncts(inner);
                let inner: Vec<&ParamExpr> = inner.iter().collect();
                known
                    .iter()
                    .filter_map(|known| negated_operand(known))
                    .any(|refuted| entailed_by(&inner, refuted))
            })
    })
}

/// What a negation (`not x`, which is `x ^ True`) negates, `None` for any
/// other proposition.
fn negated_operand(proposition: &ParamExpr) -> Option<&ParamExpr> {
    match proposition.kind() {
        mojito_types::param_expr::ParamKind::Op {
            op: ParamOp::BoolXor,
            operands,
        } => match operands.as_slice() {
            [operand, constant] if constant.as_bool() == Some(true) => Some(operand),
            _ => None,
        },
        _ => None,
    }
}

/// The operands of a disjunction, none for any other proposition.
fn disjuncts(proposition: &ParamExpr) -> &[ParamExpr] {
    match proposition.kind() {
        mojito_types::param_expr::ParamKind::Op {
            op: ParamOp::BoolOr,
            operands,
        } => operands,
        _ => &[],
    }
}

/// The element types of a pack parameter bound in a constraint environment.
fn bound_pack_types(environment: &ConstraintEnvironment<'_>, param: &ParamRef) -> Option<Vec<Ty>> {
    environment.get(param)?.type_list_elements()
}

/// Whether two compared operands are value arguments, one of them a
/// residual, which the comparison folds into a proposition.
fn residual_values(left: &TyArg, right: &TyArg) -> bool {
    left.is_value()
        && right.is_value()
        && (left.as_residual().is_some() || right.as_residual().is_some())
}

/// The type an argument is: a type argument's, or a type node's, closed or
/// not.
fn argument_type(argument: &TyArg) -> Option<&Ty> {
    match argument {
        TyArg::Ty(ty) => Some(ty),
        _ => argument.as_type_value(),
    }
}

/// The expression a value binder bound to `operand` takes, or the error
/// [`ParamContext::constant`] gives where it has none.
///
/// [`ParamContext::constant`]: mojito_types::param_expr::ParamContext::constant
fn argument_binding(operand: &TyArg) -> Result<ParamExpr, ParamError> {
    operand
        .value_expr()
        .ok_or_else(|| ParamError::NotConstant(operand.to_string()))
}

/// The origin each of a struct's origin binders, infer-only ones included,
/// takes at the instance `arguments`, by the binder's slot: the origins a
/// member's value read at the instance names in place of the struct's own.
fn struct_origin_bindings(
    info: &StructInfo,
    arguments: &[TyArg],
) -> HashMap<u32, mojito_types::origin::Origin> {
    declared_origin_bindings(info.params.decls(), arguments)
}

/// The origin each origin binder of `decls` is bound to by `arguments`,
/// one per declared binder, keyed by its binder's slot.
fn declared_origin_bindings(
    decls: &[ParamDecl],
    arguments: &[TyArg],
) -> HashMap<u32, mojito_types::origin::Origin> {
    ParamDecl::aligned_pairs(decls, arguments)
        .filter_map(|(decl, argument)| match (decl, argument) {
            (ParamDecl::Origin { origin, .. }, TyArg::Origin(bound, ..)) => {
                Some((origin.0, bound.clone()))
            }
            _ => None,
        })
        .collect()
}

/// The arguments a constraint is judged under, each under the identity of
/// the binder it binds. A binder erased from its declaration (an origin's
/// mutability) has no identity of its own and is bound under its spelling's
/// unbound reference.
#[derive(Default)]
pub(super) struct ConstraintEnvironment<'a> {
    bound: HashMap<ParamId, &'a TyArg>,
    /// The origin each bound origin binder takes, by the binder's slot, as
    /// a type operand names it (`T.IteratorType[ao]`). A slot is an index
    /// in its declaring list, so two lists bound at once (a struct's and
    /// its member's) may share one: a slot bound to two different origins
    /// is ambiguous and stays a parameter.
    origins: HashMap<u32, Option<mojito_types::origin::Origin>>,
}

impl<'a> ConstraintEnvironment<'a> {
    /// `decls` bound to `arguments`, position by position.
    pub(super) fn declared(decls: &[ParamDecl], arguments: &'a [TyArg]) -> Self {
        let mut environment = Self::default();
        environment.bind_declared(decls, arguments);
        environment
    }

    /// Each binder bound by its identity.
    pub(super) fn by_id(arguments: impl IntoIterator<Item = (ParamId, &'a TyArg)>) -> Self {
        Self {
            bound: arguments.into_iter().collect(),
            origins: HashMap::new(),
        }
    }

    pub(super) fn bind_declared(&mut self, decls: &[ParamDecl], arguments: &'a [TyArg]) {
        for (slot, origin) in declared_origin_bindings(decls, arguments) {
            self.bind_origin(slot, origin);
        }
        self.bound.extend(
            ParamDecl::aligned_pairs(decls, arguments)
                .map(|(decl, argument)| (decl.id().clone(), argument)),
        );
    }

    pub(super) fn bind_named(&mut self, scopes: &[&[ParamDecl]], name: &str, argument: &'a TyArg) {
        let spelling = name.trim_start_matches('*');
        let declared: Vec<&ParamDecl> = scopes
            .iter()
            .flat_map(|decls| decls.iter())
            .filter(|decl| !decl.is_type_pack() && decl.spelling() == spelling)
            .collect();
        if let TyArg::Origin(origin, _) = argument {
            for decl in &declared {
                if let ParamDecl::Origin { origin: slot, .. } = decl {
                    self.bind_origin(slot.0, origin.clone());
                }
            }
        }
        if declared.is_empty() {
            self.bound.insert(ParamRef::unbound(spelling).id, argument);
        }
        self.bound.extend(
            declared
                .into_iter()
                .map(|decl| (decl.id().clone(), argument)),
        );
    }

    pub(super) fn get(&self, reference: &ParamRef) -> Option<&'a TyArg> {
        self.bound.get(&reference.id).copied()
    }

    /// The origin each unambiguously bound origin binder takes, by slot.
    fn origin_bindings(&self) -> HashMap<u32, mojito_types::origin::Origin> {
        self.origins
            .iter()
            .filter_map(|(slot, origin)| Some((*slot, origin.clone()?)))
            .collect()
    }

    fn bind_origin(&mut self, slot: u32, origin: mojito_types::origin::Origin) {
        self.origins
            .entry(slot)
            .and_modify(|bound| {
                if bound.as_ref() != Some(&origin) {
                    *bound = None;
                }
            })
            .or_insert(Some(origin));
    }

    pub(super) fn arguments(&self) -> impl Iterator<Item = &'a TyArg> {
        self.bound.values().copied()
    }
}

/// A recognized `TypeList` receiver expression in a constraint position.
pub(super) enum TypeListReceiver {
    /// The pack adapter `TypeList[Ts.values]()`, naming the pack parameter.
    Pack(ParamRef),
    /// The concrete constructor `TypeList.of[...]()`, with resolved elements.
    Concrete(Vec<Ty>),
    /// A list computed from packs still open: a reversal or a concatenation.
    Derived(ParamExpr),
}

/// The pack a `.values` projection names: `Ts.values` (a `def`'s own pack)
/// or `Self.Ts.values` (a struct's pack inside its members).
pub(super) fn pack_values_projection(expression: &Expr) -> Option<&str> {
    let ExprKind::Member { object, field } = &expression.kind else {
        return None;
    };
    if field != "values" {
        return None;
    }
    match &object.kind {
        ExprKind::Identifier(pack) => Some(pack),
        ExprKind::Member {
            object: base,
            field: pack,
        } if matches!(&base.kind, ExprKind::Identifier(name) if name == "Self") => Some(pack),
        _ => None,
    }
}

/// The parameter kind of one associated-type parameter that is not an origin
/// binder ([`Checker::origin_binder_at`] classifies those), read from its raw
/// declaration: the arity and template lowering read the raw `TypeParam`.
pub(super) enum AssocParamKind {
    Value,
    Type,
}

pub(super) fn assoc_param_kind(param: &mojito_ast::ast::TypeParam) -> AssocParamKind {
    if param.value_type.is_some()
        || param
            .lone_bound()
            .is_some_and(|only| scalar_type_name(only).is_some())
    {
        AssocParamKind::Value
    } else {
        AssocParamKind::Type
    }
}

/// The receiver a parameter list is: its closed elements, the pack it
/// names, or the computed list itself.
fn type_list_receiver(list: ParamExpr) -> TypeListReceiver {
    let closed = match list.as_constant() {
        Some(CtValue::Tuple(values)) => values
            .iter()
            .map(|value| match value {
                CtValue::Type(ty) => Some(ty.clone()),
                _ => None,
            })
            .collect::<Option<Vec<_>>>(),
        _ => None,
    };
    match (closed, list.kind()) {
        (Some(types), _) => TypeListReceiver::Concrete(types),
        (None, mojito_types::param_expr::ParamKind::DeclRef(pack)) => {
            TypeListReceiver::Pack(pack.clone())
        }
        (None, _) => TypeListReceiver::Derived(list),
    }
}

/// The rejection of a per-element query over a list computed from packs
/// still open.
fn derived_list_query(list: &ParamExpr, query: &str) -> TypeError {
    TypeError::Unsupported(format!(
        "TypeList.{query} over the computed list '{list}' whose packs are still parameters"
    ))
}

/// A raw origin of type `found` read as a compile-time value, which has no
/// value form yet (R2391).
fn raw_origin_value_unsupported(found: &str) -> TypeError {
    TypeError::Unsupported(format!(
        "a raw origin of type '{found}' as a compile-time value (R2391)"
    ))
}

/// How a type expression's build failure reads
/// ([`Checker::annotation_failure`]).
enum AnnotationFailure {
    /// The failure the expression reports.
    Reported(TypeError),
    /// A name the builder could not read outside any name chain.
    Unread(String),
}

/// Every parameter a predicate-alias body references must be declared, so an
/// application can never leave a dangling operand that would silently evaluate
/// false. Pack projections are rejected here, since an application's
/// substitution binds no pack.
fn validate_predicate_params(
    constraint: &GenericConstraint,
    declared: &HashSet<&ParamId>,
) -> Result<(), TypeError> {
    use GenericConstraint::{
        And, Bool, Conforms, Eq, Ge, Gt, Le, Located, Lt, Ne, Not, Or, PackContains, PackPredicate,
        Trivial, WithMessage,
    };
    let check_param = |param: &ParamRef| {
        if declared.contains(&param.id) {
            Ok(())
        } else {
            Err(TypeError::Unsupported(format!(
                "a Bool-bodied comptime alias may reference only its own parameters \
                 ('{param}' is not declared)"
            )))
        }
    };
    let check_operand = |operand: &ConstraintOperand| match operand {
        ConstraintOperand::Param(param) => check_param(param),
        ConstraintOperand::Value(_) | ConstraintOperand::Type(_) => Ok(()),
        ConstraintOperand::PackLength(_) | ConstraintOperand::Values(_) => Err(
            TypeError::Unsupported("a pack projection in a Bool-bodied comptime alias".to_string()),
        ),
        ConstraintOperand::Expr(_) => Err(TypeError::Unsupported(
            "an arithmetic operand in a Bool-bodied comptime alias".to_string(),
        )),
    };
    match constraint {
        WithMessage(inner, _) | Located(inner, _) | Not(inner) => {
            validate_predicate_params(inner, declared)
        }
        And(left, right) | Or(left, right) => {
            validate_predicate_params(left, declared)?;
            validate_predicate_params(right, declared)
        }
        Conforms { operand, .. } => check_operand(operand),
        PackPredicate { .. } | PackContains { .. } => Err(TypeError::Unsupported(
            "a pack projection in a Bool-bodied comptime alias".to_string(),
        )),
        Trivial(_, operand) => check_operand(operand),
        Eq(left, right)
        | Ne(left, right)
        | Lt(left, right)
        | Le(left, right)
        | Gt(left, right)
        | Ge(left, right) => {
            check_operand(left)?;
            check_operand(right)
        }
        Bool(_) => Ok(()),
    }
}

/// The pack and trait of `Ts.all_conforms_to[Trait]()` (or `Self.Ts…`), read
/// off syntax.
fn pack_conformance_atom(expr: &Expr) -> Option<(&str, &str)> {
    use mojito_ast::ast::ParamArg;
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
    if field != "all_conforms_to" || !args.is_empty() || !kwargs.is_empty() {
        return None;
    }
    let pack = match &object.kind {
        ExprKind::Identifier(pack) => pack.as_str(),
        ExprKind::Member { object, field } if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self") => {
            field.as_str()
        }
        _ => return None,
    };
    let [
        ParamArg::Value(Expr {
            kind: ExprKind::Identifier(trait_name),
            ..
        }),
    ] = param_args.as_slice()
    else {
        return None;
    };
    Some((pack, trait_name))
}

/// `members` in an order that resolves each after the siblings it reads
/// through `Self` (`comptime X = Self.K + 1` above `comptime K = 3`,
/// `comptime empty_of[T: AnyType] = Self.of[T=T]` above `of`), as
/// the pin reads a struct's members in any order: declaration order among
/// independent members, and for the members of a cycle.
fn read_order<'m>(members: &[&'m StructComptime]) -> Vec<&'m StructComptime> {
    let reads: Vec<HashSet<String>> = members.iter().map(|member| self_reads(member)).collect();
    let mut placed = vec![false; members.len()];
    let mut order = Vec::with_capacity(members.len());
    let ready = |index: usize, placed: &[bool]| {
        reads[index].iter().all(|name| {
            members
                .iter()
                .zip(placed)
                .enumerate()
                .all(|(other, (member, done))| other == index || *done || member.name != *name)
        })
    };
    while let Some(next) = (0..members.len())
        .find(|&index| !placed[index] && ready(index, &placed))
        .or_else(|| placed.iter().position(|done| !done))
    {
        placed[next] = true;
        order.push(members[next]);
    }
    order
}

/// The sibling members a struct `comptime` member reads through `Self`:
/// `Self.K` in its body or clauses, `Self.K` or `Self.Of[..]` in a type.
fn self_reads(member: &StructComptime) -> HashSet<String> {
    struct Reads(HashSet<String>);
    impl mojito_ast::visit::Visitor for Reads {
        fn visit_expr(&mut self, expr: &Expr) {
            if let ExprKind::Member { object, field } = &expr.kind
                && matches!(&object.kind, ExprKind::Identifier(name) if name == "Self")
            {
                self.0.insert(field.clone());
            }
        }
    }
    let mut reads = Reads(HashSet::new());
    mojito_ast::visit::walk_struct_comptime(&mut reads, member);
    reads.0
}

/// The truth `Bool(value)` gives a closed compile-time scalar or string:
/// a nonzero number, a nonempty string. `None` for any other value.
fn ct_truth(value: &CtValue) -> Option<bool> {
    Some(match value {
        CtValue::Bool(value) => *value,
        CtValue::Int(value) | CtValue::Index(value) => *value != 0,
        CtValue::UInt(value) => *value != 0,
        CtValue::Float(bits) => f64::from_bits(*bits) != 0.0,
        CtValue::IntLiteral(value) => !value.is_zero(),
        CtValue::FloatLiteral(value) => !value.is_zero(),
        CtValue::Str(value) => !value.is_empty(),
        _ => return None,
    })
}

/// A generator's `params` as a bracket list leaving `unbound` open sees
/// them: a slot a `_` leaves keeps no default, where a slot a trailing
/// `...` unbinds keeps its own, as [`Checker::partially_bound_generator`]
/// binds a struct's.
fn unbound_generator_params(
    params: &[ParamDecl],
    unbound: &mojito_ast::call::UnboundSlots,
) -> Vec<ParamDecl> {
    params
        .iter()
        .zip(&unbound.open)
        .map(|(param, open)| {
            let mut param = param.clone();
            if *open == Some(Unbound::Hole) {
                match &mut param {
                    ParamDecl::Type { default, .. } => *default = None,
                    ParamDecl::Value {
                        default,
                        callable_default,
                        ..
                    } => {
                        *default = None;
                        *callable_default = None;
                    }
                    ParamDecl::Origin { .. } => {}
                }
            }
            param
        })
        .collect()
}

/// The unbound slot `arg` spells (`_`, `...`, or a keyword one) and the
/// expression spelling it.
fn unbound_slot(arg: &ParamArg) -> Option<(Unbound, &Expr)> {
    match arg {
        ParamArg::Named { value, .. } => unbound_slot(value),
        ParamArg::Value(value) => mojito_ast::call::unbound_marker(arg).map(|slot| (slot, value)),
    }
}

/// A read of the generator parameter `name` at `spelling`'s location.
fn parameter_read(spelling: &Expr, name: &str) -> Expr {
    let mut read = spelling.clone();
    read.kind = ExprKind::Identifier(name.to_string());
    read
}

/// Every name `value` spells, as a value or as a type.
fn names_spelled(value: &Expr) -> HashSet<String> {
    let mut names = NamesSpelled(HashSet::new());
    mojito_ast::visit::walk_expr(&mut names, value);
    names.0
}

/// The arguments a partial application binds, by their parameters' names.
struct BoundSiblings(HashMap<String, ParamArg>);

impl BoundSiblings {
    /// Spell `param`'s declaration over the bound arguments in place of
    /// the parameters they bind. The annotations substitute through their
    /// type-context view, where an applied head is no bound sibling.
    fn substitute(&self, param: &mut mojito_ast::ast::TypeParam) {
        use mojito_ast::visit::{MutVisitor, walk_annotation_names_mut, walk_expr_mut};
        for annotation in [&mut param.value_type, &mut param.callable_bound]
            .into_iter()
            .flatten()
        {
            walk_annotation_names_mut(&mut &*self, annotation, &mut |siblings, name| {
                if let ExprKind::Identifier(_) = name.kind {
                    siblings.visit_expr_mut(name);
                }
            });
        }
        if let Some(value) = &mut param.default {
            walk_expr_mut(&mut &*self, value);
        }
    }
}

impl mojito_ast::visit::MutVisitor for &BoundSiblings {
    fn visit_expr_mut(&mut self, expr: &mut Expr) {
        let ExprKind::Identifier(name) = &expr.kind else {
            return;
        };
        if let Some(ParamArg::Value(value)) = self.0.get(name) {
            *expr = value.clone();
        }
    }
}

struct NamesSpelled(HashSet<String>);

impl mojito_ast::visit::Visitor for NamesSpelled {
    fn visit_expr(&mut self, expr: &Expr) {
        if let ExprKind::Identifier(name) = &expr.kind {
            self.0.insert(name.clone());
        }
    }
}

/// The literal attribute a whitespace-free `#pop<…>` shape over one
/// operand applies: a kind change between `!pop.int_literal` and
/// `!pop.float_literal`, or a `float_literal_isa` predicate.
fn literal_attribute_op(shape: &str) -> Option<ParamOp> {
    Some(match shape {
        "#pop<int_to_float_literal<{}>>:!pop.float_literal" => ParamOp::IntToFloatLiteral,
        "#pop<float_to_int_literal<{}>>:!pop.int_literal" => ParamOp::FloatToIntLiteral,
        "#pop<float_literal_isa<nan{}>>:i1" => ParamOp::FloatLiteralIsNan,
        "#pop<float_literal_isa<neg_zero{}>>:i1" => ParamOp::FloatLiteralIsNegZero,
        "#pop<float_literal_isa<normal{}>>:i1" => ParamOp::FloatLiteralIsNormal,
        _ => return None,
    })
}

/// The operator a whitespace-free `#pop<…_literal_bin<op{},{}>>` or
/// `#pop<…_literal_cmp<pred{},{}>>` shape applies to its two literal
/// operands. `int_literal_cmp` is spelled at `!pop.int_literal` upstream
/// (`IntLiteral.__lt__`) yet returned as a `Bool`, which the pin runs, so
/// both comparison attributes are read as `i1`.
fn literal_binary_attribute_op(shape: &str) -> Option<InfixOp> {
    let (body, int) = if let Some(body) = shape
        .strip_prefix("#pop<int_literal_bin<")
        .and_then(|body| body.strip_suffix("{},{}>>:!pop.int_literal"))
    {
        (body, true)
    } else if let Some(body) = shape
        .strip_prefix("#pop<float_literal_bin<")
        .and_then(|body| body.strip_suffix("{},{}>>:!pop.float_literal"))
    {
        (body, false)
    } else {
        let predicate = shape
            .strip_prefix("#pop<int_literal_cmp<")
            .and_then(|body| body.strip_suffix("{},{}>>:!pop.int_literal"))
            .or_else(|| {
                shape
                    .strip_prefix("#pop<float_literal_cmp<")
                    .and_then(|body| body.strip_suffix("{},{}>>:i1"))
            })?;
        return Some(match predicate {
            "lt" => InfixOp::Lt,
            "le" => InfixOp::Le,
            "eq" => InfixOp::Eq,
            "ne" => InfixOp::Ne,
            "gt" => InfixOp::Gt,
            "ge" => InfixOp::Ge,
            _ => return None,
        });
    };
    Some(match (body, int) {
        ("add", _) => InfixOp::Add,
        ("sub", _) => InfixOp::Sub,
        ("mul", _) => InfixOp::Mul,
        ("floordiv", _) => InfixOp::FloorDiv,
        ("truediv", false) => InfixOp::Div,
        ("mod", true) => InfixOp::Mod,
        ("pow", true) => InfixOp::Pow,
        ("lshift", true) => InfixOp::Shl,
        ("rshift", true) => InfixOp::Shr,
        ("and", true) => InfixOp::BitAnd,
        ("xor", true) => InfixOp::BitXor,
        ("or", true) => InfixOp::BitOr,
        _ => return None,
    })
}

/// The field a whitespace-free `#kgen.param.expr<target_get_field, {},
/// "name" : !kgen.string> : T` reads, when `T` is the field's own type
/// ([`mojito_types::ct::KgenTarget::field`]).
fn target_field_read(shape: &str) -> Option<&str> {
    let (field, ty) = shape
        .strip_prefix("#kgen.param.expr<target_get_field,{},\"")?
        .split_once("\":!kgen.string>:")?;
    let expected = if mojito_types::ct::KgenTarget::is_index_field(field) {
        "index"
    } else {
        "!kgen.string"
    };
    (ty == expected && mojito_types::ct::KgenTarget::reads_field(field)).then_some(field)
}

/// Whether `expression` is an application (`f(1)`), a field chain of one
/// (`H(mk(3)).c.n`), or the `kgen.rebind` a builtin body folds to that its
/// instance judges (`rebind[Int](v)` over `v: T`).
fn applies_through_fields(expression: &ParamExpr) -> bool {
    match expression.kind() {
        mojito_types::param_expr::ParamKind::Apply { .. }
        | mojito_types::param_expr::ParamKind::Op {
            op: ParamOp::Rebind,
            ..
        } => true,
        mojito_types::param_expr::ParamKind::Field { base, .. } => applies_through_fields(base),
        _ => false,
    }
}

/// The entries of an attribute list, split at its top-level commas.
fn split_attribute_list(list: &str) -> Vec<&str> {
    let mut depth = 0_usize;
    let mut start = 0;
    let mut entries = Vec::new();
    for (at, c) in list.char_indices() {
        match c {
            '<' | '(' | '[' | '{' => depth += 1,
            '>' | ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                entries.push(list[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    let last = list[start..].trim();
    if !last.is_empty() || !entries.is_empty() {
        entries.push(last);
    }
    entries
}

/// The name an annotation's name chain is rooted at: `M` of `M`,
/// `M[Int]`, `M.Inner`, or `M[Int].Inner[0]`. `None` for any other
/// expression (a call, an operator, a conditional).
fn annotation_head(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) => Some(name),
        _ if let Some((name, _)) = expr.bracket_application() => Some(name),
        ExprKind::Member { object, .. }
        | ExprKind::Index { object, .. }
        | ExprKind::MultiIndex { object, .. } => annotation_head(object),
        _ => None,
    }
}

/// Whether `object` spells the base of a type member read through a type
/// (`M.E`, `S[Int].X`, `C.IteratorType[o].Element`, `type_of(x).T`): any
/// such spelling but `Self` itself, whose members are its own.
fn spells_member_base(object: &Expr) -> bool {
    !matches!(&object.kind, ExprKind::Identifier(name) if name == "Self")
        && spells_member_root(object)
}

/// Whether `base` is the base chain of a type member read: a name, a
/// bracket on one, a member of such a chain, an applied member
/// (`C.IteratorType[o]`), or `type_of(x)`. Its root's meaning is decided
/// by the read, never by its letter case.
fn spells_member_root(base: &Expr) -> bool {
    match &base.kind {
        ExprKind::Identifier(_) => true,
        ExprKind::Member { object, .. } => spells_member_root(object),
        ExprKind::Index { object, .. } | ExprKind::MultiIndex { object, .. } => {
            match &object.kind {
                ExprKind::Identifier(_) => true,
                ExprKind::Member { object: root, .. } => spells_member_root(root),
                _ => false,
            }
        }
        ExprKind::Call {
            name,
            args,
            kwargs,
            param_args,
        } => name == "type_of" && kwargs.is_empty() && param_args.is_empty() && args.len() == 1,
        _ => false,
    }
}

/// The member object and the one positional index of a subscript of a
/// member (`Self.IteratorType[o]`, `values.Ts[i]`). `None` for any other
/// expression.
fn member_subscript(expr: &Expr) -> Option<(&Expr, &Expr)> {
    let (object, index) = match &expr.kind {
        ExprKind::Index { object, index } if !matches!(index.kind, ExprKind::EmptySubscript) => {
            (object, index.as_ref())
        }
        ExprKind::MultiIndex { object, args } => match args.as_slice() {
            [SubscriptArg::Index(index)] => (object, index),
            _ => return None,
        },
        _ => return None,
    };
    matches!(object.kind, ExprKind::Member { .. }).then_some((object.as_ref(), index))
}

#[cfg(test)]
mod body_spelling_tests {
    use super::super::expr_builders::{call, ident, index, int, member, multi_index};
    use super::spells_member_root;

    #[test]
    fn a_member_root_is_read_whatever_its_case() {
        for base in [
            ident("M"),
            ident("t"),
            index(ident("S"), ident("Int")),
            index(member(ident("C"), "IteratorType"), ident("o")),
            call("type_of", vec![ident("x")]),
        ] {
            assert!(spells_member_root(&base), "{base:?}");
        }
        for base in [
            call("f", vec![]),
            int(3),
            call("type_of", vec![ident("a"), ident("b")]),
            multi_index(call("f", vec![]), vec![int(1), int(2)]),
        ] {
            assert!(!spells_member_root(&base), "{base:?}");
        }
    }
}
