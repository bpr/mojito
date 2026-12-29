//! Reflection under the checker, the one answerer above `native::mono`: a
//! `reflect[T]` query is answered from the struct table when its subject is a
//! registered struct whose fields have resolved, and as a `ParamKind::Reflect`
//! node when the subject is still a parameter or is a struct whose own member
//! reads it while its fields resolve, so a body reading a reflection handle
//! validates with its parameters symbolic. The emitter carries a node as the
//! parameter constant `record_reflection_value` records, which `native::mono`
//! answers per instance. No reflection is evaluated above the check. See
//! `docs/symbol-map.md`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::ParamArg;
use mojito_ast::lang_items::LangItem;
use mojito_checked::checked::ReflectedFieldStep;
use mojito_dialect::kgen::param::PayloadReflect;
use mojito_dialect::kgen::param::list::list_get;
use mojito_dialect::kgen::param::type_value::reflection_value;
use mojito_dialect::kgen::param::value::PayloadValue;
use mojito_dialect::kgen::types::StringType;
use mojito_dialect::lit::origin::static_at;
use mojito_dialect::lit::types::{StructType, TraitType};
use mojito_dialect::reflected_names::reflected_type_name;
use mojito_types::param_expr::{MetaTy, ParamKind, ReflectQuery, TypeNameForm};

impl Checker<'_> {
    /// The type of a reflection read in a value position: a count, an index,
    /// or an `is_struct()` answer, the `field_names()` list called in place
    /// (the `Array` the pin's query returns) or an element of it, the length
    /// of either list, or a construction of a field type (`FT()`,
    /// `types[i]()`). `None` when `expr` reads no reflection handle. A bare
    /// handle or field-type list is no runtime value, so its `comptime`
    /// binding is kept for inlining at its compile-time uses.
    pub(super) fn infer_reflection(&self, expr: &Expr) -> Result<Option<AstType>, TypeError> {
        match &expr.kind {
            ExprKind::Identifier(name) => match self.local_comptime_value(name) {
                Some(bound) => self.infer_reflection(bound),
                None => Ok(None),
            },
            ExprKind::Invoke {
                callee,
                param_args,
                args,
                kwargs,
            } if let ExprKind::Member { object, field } = &callee.kind
                && field == "field_ref"
                && let Some(subject) = self.reflection_handle(object)? =>
            {
                self.infer_reflected_field_ref(expr, subject, param_args, args, kwargs)
                    .map(Some)
            }
            ExprKind::MethodCall { .. } | ExprKind::Invoke { .. } => {
                match self.reflection_query_of(expr)? {
                    Some((subject, query)) => {
                        let value = self.eval_reflection(subject, query.clone())?;
                        let names = (query == ReflectQuery::FieldNames)
                            .then(|| self.reflected_names_array_ty(&value))
                            .transpose()?
                            .flatten();
                        let ty = match names {
                            Some(ty) => ty,
                            None => self.reflection_value_ty(subject, &query, &value)?,
                        };
                        self.record_reflection_value(expr, &value)?;
                        Ok(Some(ty))
                    }
                    None => Ok(None),
                }
            }
            ExprKind::Index { object, index } => match self.reflection_list(object)? {
                Some((ReflectQuery::FieldNames, list)) => {
                    self.reject_bound_list_crossing(object, &list)?;
                    let index = self.reflection_index(index)?;
                    // An element is the `StaticString` of the field's
                    // name, as upstream's list of `StaticString`s holds.
                    let list = self.expr_param(held(self.seam.key(&list))?)?;
                    let list = held(self.seam.param(list))?;
                    let string = self.held_type(StringType::get(self.ctx))?;
                    let name = self
                        .param_context
                        .list_get(&list, &index)
                        .and_then(|element| {
                            self.param_context.field(
                                &element,
                                mojito_types::ct::LITERAL_VALUE_MEMBER,
                                mojito_types::param_expr::MetaTy::value(string),
                            )
                        });
                    let name = self.static_string_of(name.map_err(param_error)?)?;
                    self.record_reflection_value(expr, &self.param_context.argument_node(name))?;
                    Ok(Some(self.static_string_ty()))
                }
                Some(_) => Err(TypeError::NotComptime(
                    "a reflected field type is not a runtime value; construct it, or use it in \
                     a type position"
                        .to_string(),
                )),
                None => Ok(None),
            },
            ExprKind::Member { object, field } if field == "length" => {
                Ok(self.reflection_list_length(expr, object)?)
            }
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if super::builtins::names_len(name)
                && param_args.is_empty()
                && args.len() == 1
                && kwargs.is_empty() =>
            {
                Ok(self.reflection_list_length(expr, &args[0])?)
            }
            // `types[i]()`: a construction of the field type at `i`.
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if args.is_empty()
                && kwargs.is_empty()
                && let [ParamArg::Value(index)] = param_args.as_slice()
                && let Some(bound) = self.local_comptime_value(name)
                && let Some((ReflectQuery::FieldTypes, list)) = self.reflection_list(bound)? =>
            {
                let element = self.reflection_list_element(&list, index)?;
                self.construct_dependent(expr.source_span(), element)
                    .map(Some)
            }
            // `FT()`: a construction of a field type bound as a local alias.
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if param_args.is_empty()
                && args.is_empty()
                && kwargs.is_empty()
                && let Some(alias) = self.lookup_tparam(name)
                && alias.expression(self.ctx).is_some() =>
            {
                self.construct_dependent(expr.source_span(), alias)
                    .map(Some)
            }
            _ => Ok(None),
        }
    }

    /// A type-name intrinsic's call at `span` over `subject`
    /// (`_unqualified_type_name[T]()`): the `StaticString` upstream's
    /// constructs from `#kgen.get_type_name`, recorded as the parameter
    /// value the elaborator answers per instance over a symbolic subject.
    pub(super) fn reflected_static_name(
        &self,
        span: SourceSpan,
        subject: AstType,
        form: TypeNameForm,
    ) -> Result<AstType, TypeError> {
        let query = ReflectQuery::TypeName(form);
        let value = self.eval_reflection(subject, query.clone())?;
        let ty = self.reflection_value_ty(subject, &query, &value)?;
        self.record_param_value(span, &value)?;
        Ok(ty)
    }

    /// `materialize[names]()` of a field-name list in the executable check:
    /// the list is over a type parameter (the crossing pass folds a closed
    /// one), so the call is the parameter value the emitter carries and the
    /// elaborator constructs per instance as the `Array` it types as. A
    /// field-type list is no runtime value here. `None` when `operand` is no
    /// reflected list.
    pub(super) fn materialized_reflection_list(
        &self,
        span: &SourceSpan,
        operand: &Expr,
    ) -> Result<Option<AstType>, TypeError> {
        match self.reflection_list(operand)? {
            Some((ReflectQuery::FieldNames, list)) => {
                let ty = self.reflected_names_array_ty(&list)?.ok_or_else(|| {
                    TypeError::NotComptime(
                        "materialize[...]() of a field-name list whose length is unknown"
                            .to_string(),
                    )
                })?;
                self.record_param_value(span.clone(), &list)?;
                Ok(Some(ty))
            }
            Some(_) => Err(TypeError::NotComptime(
                "type-valued or symbolic comptime values cannot materialize at runtime".to_string(),
            )),
            None => Ok(None),
        }
    }

    /// The compile-time value of a reflection query, or of the length of a
    /// reflected list (`len(names)`, `names.length`), for the constant and
    /// dependent-expression evaluators. `None` when `expr` is neither.
    pub(super) fn eval_reflection_expr(&self, expr: &Expr) -> Result<Option<ParamExpr>, TypeError> {
        if let Some((subject, query)) = self.reflection_query_of(expr)? {
            return self.eval_reflection(subject, query).map(Some);
        }
        let measured = match &expr.kind {
            ExprKind::Member { object, field } if field == "length" => object,
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if super::builtins::names_len(name) && param_args.is_empty() && kwargs.is_empty() => {
                match args.as_slice() {
                    [list] => list,
                    _ => return Ok(None),
                }
            }
            _ => return Ok(None),
        };
        Ok(self
            .reflection_list(measured)?
            .and_then(|(_, list)| self.reflection_list_count(&list)))
    }

    /// The type a reflection handle chain denotes in a compile-time position
    /// spelled as an expression: `types[i]`, `r.field_at[i].T`,
    /// `r.field["x"].T`, or a bound name of one.
    pub(super) fn reflected_type_operand(&self, expr: &Expr) -> Result<Option<AstType>, TypeError> {
        match &expr.kind {
            ExprKind::Identifier(name) => match self.local_comptime_value(name) {
                Some(bound) => self.reflected_type_operand(bound),
                None => Ok(None),
            },
            ExprKind::Member { object, field } if field == "T" => self.reflection_handle(object),
            ExprKind::Index { object, index } => match self.reflection_list(object)? {
                Some((ReflectQuery::FieldTypes, list)) => {
                    self.reflection_list_element(&list, index).map(Some)
                }
                _ => Ok(None),
            },
            _ => Ok(None),
        }
    }

    /// The element of a reflected field-type list a local `comptime` binds
    /// (`types[i]` over `comptime types = reflect[P].field_types()`), as
    /// [`Self::reflected_type_operand`] reads it. `None` for any other
    /// expression.
    pub(super) fn reflected_type_element(&self, expr: &Expr) -> Option<Result<AstType, TypeError>> {
        let ExprKind::Index { object, .. } = &expr.kind else {
            return None;
        };
        let ExprKind::Identifier(name) = &object.kind else {
            return None;
        };
        self.local_comptime_value(name)?;
        self.reflected_type_operand(expr).transpose()
    }

    /// Answer a query: from the struct table for a registered struct (its
    /// arguments, symbolic or not, bind the field types), `SIMD` included,
    /// so a scalar answers from `SIMD`'s one `_mlir_value` field as at the
    /// pin; `True` for `is_struct()` of any other closed type; and a `ParamKind::Reflect`
    /// node for a subject that is still a parameter. A struct whose fields
    /// have yet to resolve has no table to answer from: a struct member's
    /// query is the node too, which mono folds, as upstream's member is
    /// lazy, and any other read fails so the module constant holding it
    /// binds in the declaration pass instead. A type-name query is the
    /// `StaticString` upstream's `name()` and `base_name()` construct over
    /// the type's `!kgen.string` name.
    pub(super) fn eval_reflection(
        &self,
        subject: AstType,
        query: ReflectQuery,
    ) -> Result<ParamExpr, TypeError> {
        let open = self.is_open_subject(subject) || subject.is_symbolic(self.ctx);
        let shape = held(self.seam.param(self.shape(subject)))?;
        let node = |query| self.param_context.reflect_query(&shape, query);
        if matches!(query, ReflectQuery::TypeName(_)) {
            let name = if open {
                node(query)
            } else {
                let name = self.closed_reflection(subject, &query, None)?;
                self.param_context
                    .constant(held(self.seam.constant(&name))?)
                    .map_err(param_error)?
            };
            return self
                .static_string_of(name)
                .map(|name| self.param_context.argument_node(name));
        }
        let fields = match self.reflected_struct(subject) {
            Some((_, info)) if !info.fields_resolved() => {
                if self.self_ty.is_none() {
                    info.fields.demand();
                    return Err(TypeError::NotComptime(format!(
                        "the fields of '{}' are not resolved yet",
                        self.spelled_type(subject)
                    )));
                }
                return Ok(self.param_context.argument_node(node(query)));
            }
            Some((applied, info)) => Some(self.fields_at(&applied, info)),
            None if open => return Ok(self.param_context.argument_node(node(query))),
            None => None,
        };
        let value = self.closed_reflection(subject, &query, fields.as_deref())?;
        self.reflection_answer(&value)
    }

    /// The answer to `query` of the closed type `subject`, a struct of the
    /// fields `fields`.
    fn closed_reflection(
        &self,
        subject: AstType,
        query: &ReflectQuery,
        fields: Option<&[(String, TypeHandle)]>,
    ) -> Result<PayloadValue, TypeError> {
        reflection_value(
            self.ctx,
            subject.0,
            &PayloadReflect::from_query(query),
            fields,
            &|ty, form| {
                reflected_type_name(self.ctx, ty, form, &|name| {
                    self.structs.get(name).map(|info| info.module.clone())
                })
            },
        )
        .map_err(|error| TypeError::NotComptime(error.to_string()))
    }

    /// Whether the reflection subject `ty` is itself a parameter, `Self`, or
    /// an expression an instantiation answers.
    fn is_open_subject(&self, ty: AstType) -> bool {
        ty.type_binder(self.ctx).is_some()
            || ty.is_self_type(self.ctx)
            || ty.expression(self.ctx).is_some()
    }

    /// The registered struct the reflection subject `ty` applies, with its
    /// declaration.
    fn reflected_struct(&self, ty: AstType) -> Option<(StructType, &StructInfo)> {
        let applied = ty.dyn_cast::<StructType>(self.ctx)?.clone();
        let info = self.structs.get(&applied.symbol)?;
        Some((applied, info))
    }

    /// The fields of the struct `info` declares, at `applied`'s arguments.
    fn fields_at(&self, applied: &StructType, info: &StructInfo) -> Vec<(String, TypeHandle)> {
        info.fields
            .iter()
            .map(|(field, ty)| {
                let ty = self.substitute_at(ty.handle(), info, &applied.args);
                (field.clone(), ty.0)
            })
            .collect()
    }

    /// The node a closed subject's answer is: a list of field types,
    /// which may still hold a parameter (`Self.T`), is one type list
    /// ([`ParamContext::type_list`]), as upstream's list over a parameter is
    /// one attribute; any other answer its constant.
    ///
    /// [`ParamContext::type_list`]: mojito_types::param_expr::ParamContext::type_list
    fn reflection_answer(&self, value: &PayloadValue) -> Result<ParamExpr, TypeError> {
        let types = match value {
            PayloadValue::Tuple(values) => values
                .iter()
                .map(|value| match value {
                    PayloadValue::Type(ty) => Some(*ty),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>(),
            _ => None,
        };
        let Some(types) = types else {
            return held(self.seam.constant(value))
                .map(|value| self.param_context.value_argument(value));
        };
        let types = types
            .into_iter()
            .map(|ty| self.held_type(ty))
            .collect::<Result<_, _>>()?;
        Ok(self
            .param_context
            .argument_node(self.param_context.type_list(types)))
    }

    /// `StaticString(_kgen=name)`, the application of `StringSpan`'s
    /// `!kgen.string` initializer the elaborator applies once `name` is
    /// closed, as upstream's `name()` and `base_name()` construct one.
    pub(super) fn static_string_of(&self, name: ParamExpr) -> Result<ParamExpr, TypeError> {
        let owner = LangItem::StringSpan.linked();
        let initializer = self
            .structs
            .get(owner)
            .and_then(|info| info.methods.get("__init__"))
            .and_then(|overloads| {
                overloads.iter().find(|sig| {
                    sig.names == ["_kgen"]
                        && matches!(sig.param_handles(self.ctx).as_slice(), [param]
                            if param.isa::<StringType>(self.ctx))
                })
            })
            .ok_or_else(|| {
                TypeError::Unsupported(
                    "reflect[T].name() needs StringSpan's '_kgen' initializer".to_string(),
                )
            })?;
        let static_string = self.held_type(self.static_string_ty())?;
        Ok(self.param_context.apply(
            &mojito_symbol::symbol::qualified_method_symbol(
                owner,
                "__init__",
                initializer.overload.as_deref(),
            ),
            &[self.param_context.type_shape(static_string.clone()), name],
            mojito_types::param_expr::MetaTy::value(static_string),
        ))
    }

    /// `StaticString`, `StringSpan[ImmStaticOrigin]`: every origin binder of
    /// `StringSpan`'s declared list at the static origin, its implicit
    /// `_mlir_origin` included, and its `mut` the immutable one.
    fn static_string_ty(&self) -> AstType {
        let params = (self.structs.get(LangItem::StringSpan.linked()))
            .map_or_else(|| TableParams::empty(self.ctx), |info| info.params.clone());
        let storage = static_at(self.ctx, false).origin;
        let origins = super::origins::declared_origin_binders(self.ctx, &params);
        let origins = origins.map(|_| storage);
        let arguments = self.place_struct_origins(&params, Vec::new(), origins, &[]);
        self.applied(LangItem::StringSpan.linked(), arguments)
    }

    /// The defining expression of a function-local `comptime` binding kept
    /// for inlining, innermost scope first.
    pub(super) fn local_comptime_value(&self, name: &str) -> Option<&Expr> {
        self.local_comptime_values
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .or_else(|| self.installed_comptime_value(name))
    }

    /// `FT()` over a reflected field type, the construction at `span`: the
    /// type must be proved `Defaultable`, as the pin requires. The
    /// construction is recorded for the emitter, which constructs the type the
    /// expression denotes.
    pub(super) fn construct_dependent(
        &self,
        span: SourceSpan,
        ty: AstType,
    ) -> Result<AstType, TypeError> {
        if !self.default_constructs(ty) {
            return Err(TypeError::BadCall {
                func: "__init__".to_string(),
                reason: format!(
                    "type '{}' does not conform to trait '{}'; either prove the \
                     conformance with 'conforms_to', or add conformance",
                    ty.display(self.printer()),
                    LangItem::Defaultable.name()
                ),
            });
        }
        self.record_default_construction(span, "__init__", &self.held_type(ty)?)?;
        Ok(ty)
    }

    /// `reflect[T].field_ref[idx](s)`: a reference to field `idx` of `s`,
    /// typed as upstream's static method `field_ref[idx: Int](ref s: T) ->
    /// ref[s] _field_types_of[T]()[idx]`. Its origin and mutability are the
    /// argument's, and the step its body's `lit.ref.struct.ger` takes is
    /// recorded beside the reference result: the field's name once the
    /// subject is a struct and the index is closed, else the index, which
    /// the elaborator closes per instance.
    fn infer_reflected_field_ref(
        &self,
        expr: &Expr,
        subject: AstType,
        param_args: &[ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<AstType, TypeError> {
        let ([ParamArg::Value(index)], [argument], []) = (param_args, args, kwargs) else {
            return Err(TypeError::BadCall {
                func: "field_ref".to_string(),
                reason: "expected one Int parameter and one positional argument".to_string(),
            });
        };
        let index = self.reflection_index(index)?;
        let (step, field_ty) = if let Some(fields) = self.reflected_fields(subject)?
            && let Some(position) = index.as_i64()
        {
            let (name, ty) = usize::try_from(position)
                .ok()
                .and_then(|position| fields.get(position))
                .ok_or_else(|| {
                    TypeError::NotComptime(format!(
                        "field index {position} is out of range for '{}' with {} fields",
                        subject.display(self.printer()),
                        fields.len()
                    ))
                })?;
            (ReflectedFieldStep::Named(name.clone()), AstType(*ty))
        } else {
            let list = self.eval_reflection(subject, ReflectQuery::FieldTypes)?;
            let ty = self.reflection_list_get(&list, &index)?;
            (ReflectedFieldStep::At(index), ty)
        };
        let actual = self.argument_reference_actual(argument)?;
        let referent = AstType(actual.referent);
        if !referent.is_equal_canon(self.ctx, subject) {
            return Err(TypeError::BadCall {
                func: "field_ref".to_string(),
                reason: format!(
                    "value passed to 's' cannot be converted from '{}' to ref '{}'",
                    referent.display(self.printer()),
                    subject.display(self.printer())
                ),
            });
        }
        let reference = over(actual, field_ty);
        let mut record = self.record_at(expr.source_span());
        record.reference_result = Some(reference);
        record.reflected_field = Some(step);
        Ok(field_ty)
    }

    /// The fields of a reflected struct subject whose fields have resolved,
    /// at the subject's arguments; `None` while the subject is a parameter
    /// or a struct still resolving them. Any other subject has no fields a
    /// reference can select.
    fn reflected_fields(
        &self,
        reflected: AstType,
    ) -> Result<Option<Vec<(String, TypeHandle)>>, TypeError> {
        if self.is_open_subject(reflected) {
            return Ok(None);
        }
        let (applied, info) = self.reflected_struct(reflected).ok_or_else(|| {
            TypeError::Unsupported(format!(
                "reflect[{}].field_ref over a type that is not a struct",
                reflected.display(self.printer())
            ))
        })?;
        Ok(info
            .fields_resolved()
            .then(|| self.fields_at(&applied, info)))
    }

    /// The handle and query an expression reads: `r.field_count()`,
    /// `r.is_struct()`, `r.field_names()`, `r.field_types()`,
    /// `r.field_index["x"]()`, with `r` a handle expression or a bound name,
    /// or the type-name intrinsic `_unqualified_type_name[T]()`.
    fn reflection_query_of(
        &self,
        expr: &Expr,
    ) -> Result<Option<(AstType, ReflectQuery)>, TypeError> {
        match &expr.kind {
            ExprKind::Identifier(name) => match self.local_comptime_value(name) {
                Some(bound) => self.reflection_query_of(bound),
                None => Ok(None),
            },
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if name == "_unqualified_type_name" && args.is_empty() && kwargs.is_empty() => {
                let [argument] = param_args.as_slice() else {
                    return Ok(None);
                };
                let subject = self.type_param_argument(argument, "_unqualified_type_name")?;
                Ok(Some((
                    subject,
                    ReflectQuery::TypeName(TypeNameForm::Unqualified),
                )))
            }
            ExprKind::MethodCall {
                object,
                method,
                args,
                kwargs,
            } if args.is_empty() && kwargs.is_empty() => {
                let Some(subject) = self.reflection_handle(object)? else {
                    return Ok(None);
                };
                let query = match method.as_str() {
                    "is_struct" => ReflectQuery::IsStruct,
                    "field_count" => ReflectQuery::FieldCount,
                    "field_names" => ReflectQuery::FieldNames,
                    "field_types" => ReflectQuery::FieldTypes,
                    "name" => ReflectQuery::TypeName(TypeNameForm::Name {
                        qualified_builtins: false,
                    }),
                    "base_name" => ReflectQuery::TypeName(TypeNameForm::Base),
                    _ => {
                        return Err(no_such_reflection_method(
                            &self.spelled_type(subject),
                            method,
                        ));
                    }
                };
                Ok(Some((subject, query)))
            }
            ExprKind::Invoke {
                callee,
                param_args,
                args,
                kwargs,
            } if args.is_empty() && kwargs.is_empty() => {
                let ExprKind::Member { object, field } = &callee.kind else {
                    return Ok(None);
                };
                let Some(subject) = self.reflection_handle(object)? else {
                    return Ok(None);
                };
                match field.as_str() {
                    "field_index" => Ok(Some((
                        subject,
                        ReflectQuery::FieldIndex(reflection_field_name(param_args)?),
                    ))),
                    "field_type" => Err(removed_field_type()),
                    "name" => Ok(Some((
                        subject,
                        ReflectQuery::TypeName(TypeNameForm::Name {
                            qualified_builtins: self.qualified_builtins(param_args)?,
                        }),
                    ))),
                    _ => Err(no_such_reflection_method(
                        &self.spelled_type(subject),
                        field,
                    )),
                }
            }
            _ => Ok(None),
        }
    }

    /// The one keyword parameter of `name[qualified_builtins=…]()`, a
    /// compile-time `Bool`.
    fn qualified_builtins(&self, param_args: &[ParamArg]) -> Result<bool, TypeError> {
        let value = match param_args {
            [] => return Ok(false),
            [ParamArg::Named { name, value }] if name == "qualified_builtins" => match &**value {
                ParamArg::Value(value) => self
                    .compile_dependent_ct_expr(value)
                    .map_err(|_| TypeError::DynamicParameterValue)?,
                ParamArg::Named { .. } => return Err(no_qualified_builtins()),
            },
            _ => return Err(no_qualified_builtins()),
        };
        match self.constant(value) {
            Some(PayloadValue::Bool(qualified)) => Ok(*qualified),
            _ => Err(TypeError::Unsupported(
                "reflect[T].name[qualified_builtins=…]() over a Bool that is not a constant"
                    .to_string(),
            )),
        }
    }

    /// The subject type of a reflection handle expression: `reflect[X]`, a
    /// bound handle name, or a `field_at[i]` / `field[name]` selection on one.
    pub(super) fn reflection_handle(&self, expr: &Expr) -> Result<Option<AstType>, TypeError> {
        match &expr.kind {
            _ if let Some(("reflect", args)) = expr.bracket_application() => {
                self.reflection_subject(expr, &args).map(Some)
            }
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if name == "reflect" && args.is_empty() && kwargs.is_empty() => {
                self.reflection_subject(expr, param_args).map(Some)
            }
            ExprKind::Identifier(name) => match self.local_comptime_value(name) {
                Some(bound) => self.reflection_handle(bound),
                None => Ok(None),
            },
            ExprKind::Index { object, index } => {
                let ExprKind::Member {
                    object: inner,
                    field,
                } = &object.kind
                else {
                    return Ok(None);
                };
                if !matches!(field.as_str(), "field" | "field_at" | "field_type") {
                    return Ok(None);
                }
                let Some(subject) = self.reflection_handle(inner)? else {
                    return Ok(None);
                };
                self.reflection_selector(subject, field, index).map(Some)
            }
            _ => Ok(None),
        }
    }

    /// `field_at[index]` / `field[name]` over a subject: the selected field's
    /// type, dependent while the subject is a parameter.
    fn reflection_selector(
        &self,
        subject: AstType,
        selector: &str,
        index: &Expr,
    ) -> Result<AstType, TypeError> {
        match selector {
            "field_at" => {
                let list = self.eval_reflection(subject, ReflectQuery::FieldTypes)?;
                self.reflection_list_element(&list, index)
            }
            "field" => {
                let ExprKind::Str(name) = &index.kind else {
                    return Err(TypeError::NotComptime(
                        "reflection field name must be a string literal".to_string(),
                    ));
                };
                let answer =
                    self.eval_reflection(subject, ReflectQuery::FieldNamed(name.clone()))?;
                match answer.as_constant() {
                    Some(CtValue::Type(ty)) => self.type_handle(ty),
                    None => Ok(self.denoted_by(held(self.seam.key(&answer))?)),
                    Some(_) => Err(TypeError::InvariantViolation(format!(
                        "reflected field '{name}' answered '{answer}' rather than a type"
                    ))),
                }
            }
            "field_type" => Err(removed_field_type()),
            _ => Err(no_such_reflection_method(
                &self.spelled_type(subject),
                selector,
            )),
        }
    }

    /// The type `reflect[...]` applies to. `Self` is the enclosing struct at
    /// its own parameters, or the abstract `Self` of a trait body.
    /// The subject type of the application `reflect[args]` at `application`,
    /// recording what its bracket argument bound to.
    fn reflection_subject(
        &self,
        application: &Expr,
        args: &[ParamArg],
    ) -> Result<AstType, TypeError> {
        let [argument] = args else {
            return Err(TypeError::WrongTypeArgCount {
                name: "reflect".to_string(),
                expected: 1,
                got: args.len(),
            });
        };
        let subject = if let ParamArg::Value(Expr {
            kind: ExprKind::Identifier(name),
            ..
        }) = argument
            && name == "Self"
        {
            (self.self_ty.as_ref()).map_or_else(|| AstType::self_type(self.ctx), TableType::handle)
        } else {
            self.type_param_argument(argument, "reflect")?
        };
        let attributes = DeclaredAttributes::of_builtin(
            "reflect",
            T_PARAMS,
            args,
            self.types_attributes(args, &[subject]),
        )?;
        self.record_declared_attributes(application.source_span(), &attributes);
        Ok(subject)
    }

    /// A `field_names()` or `field_types()` read, with its value.
    pub(super) fn reflection_list(
        &self,
        expr: &Expr,
    ) -> Result<Option<(ReflectQuery, ParamExpr)>, TypeError> {
        match self.reflection_query_of(expr)? {
            Some((subject, query @ (ReflectQuery::FieldNames | ReflectQuery::FieldTypes))) => {
                let value = self.eval_reflection(subject, query.clone())?;
                Ok(Some((query, value)))
            }
            _ => Ok(None),
        }
    }

    /// Element `index` of a reflected field-type list at a compile-time
    /// index already compiled.
    pub(super) fn reflection_list_get(
        &self,
        list: &ParamExpr,
        index: &ParamExpr,
    ) -> Result<AstType, TypeError> {
        // A generic struct's own fields at its parameters are types no
        // constant holds: the element is their selection, typed `AnyType`
        // as the pin's `_field_types_of[T]` is a
        // `!kgen.param_list<AnyType>`.
        if let Some(types) = list.type_list_elements() {
            let any_type = TraitType::get(self.ctx, vec!["AnyType".to_string()]);
            let any_type = MetaTy::Trait(self.held_type(any_type)?);
            return self
                .param_context
                .select_as(types, index, &any_type)
                .map_err(param_error)
                .and_then(|element| held(self.seam.key(&element)))
                .map(|element| self.denoted_by(element));
        }
        let (list, index) = (held(self.seam.key(list))?, held(self.seam.key(index))?);
        list_get(self.ctx, self.expr_param(list)?, index, None, None)
            .map_err(param_error)
            .map(|element| self.denoted_by(element))
    }

    /// The length of a `field_names()` or `field_types()` list read at
    /// `expr`: an `Int`, which over a symbolic subject is its field count,
    /// as upstream sizes both lists by `_field_types_of[T]().length`.
    fn reflection_list_length(
        &self,
        expr: &Expr,
        list: &Expr,
    ) -> Result<Option<AstType>, TypeError> {
        let Some((query, value)) = self.reflection_list(list)? else {
            return Ok(None);
        };
        if query == ReflectQuery::FieldNames {
            self.reject_bound_list_crossing(list, &value)?;
        }
        if let Some(count) = self.reflection_list_count(&value) {
            self.record_reflection_value(expr, &count)?;
        }
        Ok(Some(AstType::int(self.ctx)))
    }

    /// A runtime read through a `comptime` binding of a field-name list
    /// (`names[i]`, `len(names)`) would materialize the whole list, which is
    /// not implicitly copyable, as the pin rejects any compile-time `Array`
    /// read at runtime. A query spelled in place is a runtime call, and a
    /// compile-time position reads the binding where it stands.
    fn reject_bound_list_crossing(&self, list: &Expr, value: &ParamExpr) -> Result<(), TypeError> {
        if !matches!(list.kind, ExprKind::Identifier(_)) || !self.crosses_to_runtime() {
            return Ok(());
        }
        let length = self
            .reflection_list_count(value)
            .map_or_else(|| "_".to_string(), |count| count.to_string());
        Err(TypeError::ComptimeCrossing(format!(
            "{}[{}, {}({length})]",
            LangItem::Array.name(),
            LangItem::String.name(),
            LangItem::Int.name()
        )))
    }

    /// The element count of a reflected list value: a list's length when
    /// it is known, a symbolic one's field count query.
    fn reflection_list_count(&self, list: &ParamExpr) -> Option<ParamExpr> {
        if let ParamKind::Reflect { subject, .. } = list.kind() {
            return Some(
                self.param_context.argument_node(
                    self.param_context
                        .reflect_query(subject, ReflectQuery::FieldCount),
                ),
            );
        }
        list.value_list_elements().map(|elements| {
            self.param_context
                .value_argument(CtValue::Int(elements.len() as i64))
        })
    }

    /// Record the answer to a query read as a runtime value at `expr`, as the
    /// constant the emitter carries: the elaborator answers one over a subject
    /// that is still a parameter per instance. A closed answer reaches here
    /// where its subject was not (`reflect[Self].field_count()` in a generic
    /// struct's method), so the crossing pass could not fold it.
    fn record_reflection_value(&self, expr: &Expr, value: &ParamExpr) -> Result<(), TypeError> {
        self.record_param_value(expr.source_span(), value)
    }

    /// The runtime `Array` a field-name list materializes as: `String`
    /// elements, sized by the list's count.
    fn reflected_names_array_ty(&self, list: &ParamExpr) -> Result<Option<AstType>, TypeError> {
        self.reflection_list_count(list)
            .map(|count| {
                let element = self.applied(LangItem::String.linked(), Vec::new());
                let arguments = vec![
                    PayloadTyArg::Ty(element.0),
                    held(self.seam.value_argument(&count))?,
                ];
                Ok(self.applied(LangItem::Array.linked(), arguments))
            })
            .transpose()
    }

    /// The runtime type of a scalar query's answer: an `Int`, a `Bool`; a
    /// field-type list is a compile-time value only.
    fn reflection_value_ty(
        &self,
        subject: AstType,
        query: &ReflectQuery,
        value: &ParamExpr,
    ) -> Result<AstType, TypeError> {
        match value.as_constant() {
            Some(CtValue::Int(_) | CtValue::IntLiteral(_)) => Ok(AstType::int(self.ctx)),
            Some(CtValue::Bool(_)) => Ok(AstType::bool(self.ctx)),
            None if let Some(ty) = value.meta().as_value() => self.type_handle(ty),
            _ => Err(TypeError::NotComptime(format!(
                "'reflect[{}].{query}' is a compile-time list; bind it with 'comptime' \
                 and index it",
                self.spelled_type(subject)
            ))),
        }
    }

    /// Record `value` as the parameter constant read at `span`. A read
    /// re-inferred keeps the temporary a borrow of it already materialized
    /// (`materialize[names]()[0]`).
    fn record_param_value(&self, span: SourceSpan, value: &ParamExpr) -> Result<(), TypeError> {
        if value.is_placeholder() {
            return Ok(());
        }
        let mut record = self.record_at(span.clone());
        if let Some((recorded, literal_target)) = record.param_constant_mut() {
            *recorded = value.clone();
            *literal_target = None;
            return Ok(());
        }
        drop(record);
        self.record_param_read(span, held(self.seam.key(value))?, None)
    }

    /// Element `index` of a reflected field-type list: a closed list selects
    /// (a constant index folds to the field's type), a symbolic one is the
    /// dependent element, as a pack element is.
    fn reflection_list_element(
        &self,
        list: &ParamExpr,
        index: &Expr,
    ) -> Result<AstType, TypeError> {
        let index = self.reflection_index(index)?;
        self.reflection_list_get(list, &index)
    }

    /// A compile-time `Int` index over the parameters and `comptime for`
    /// variables in scope.
    fn reflection_index(&self, index: &Expr) -> Result<ParamExpr, TypeError> {
        let index = self
            .compile_dependent_ct_expr(index)
            .map_err(|_| TypeError::TypeMismatch {
                expected: "a compile-time Int index".to_string(),
                found: "a runtime value".to_string(),
                context: "reflected field index".to_string(),
            })?;
        held(self.seam.param(index))
    }
}

/// Whether `expr` spells a reflection handle: `reflect[X]`, or a
/// `field[name]` / `field_at[i]` selection on one. A `comptime` binding of
/// one is the handle the check reads at each use, never a type alias.
pub(super) fn spells_reflection_handle(expr: &Expr) -> bool {
    if let Some((name, _)) = expr.bracket_application() {
        return name == "reflect";
    }
    match &expr.kind {
        ExprKind::Call { name, .. } => name == "reflect",
        ExprKind::Index { object, .. } => matches!(&object.kind,
            ExprKind::Member { object, field }
                if matches!(field.as_str(), "field" | "field_at" | "field_type")
                    && spells_reflection_handle(object)),
        _ => false,
    }
}

/// The one string parameter of `field_index[name]()`, positional or named.
fn reflection_field_name(param_args: &[ParamArg]) -> Result<String, TypeError> {
    let literal = |argument: &ParamArg| match argument {
        ParamArg::Value(Expr {
            kind: ExprKind::Str(name),
            ..
        }) => Some(name.clone()),
        _ => None,
    };
    match param_args {
        [argument @ ParamArg::Value(_)] => literal(argument),
        [ParamArg::Named { name, value }] if name == "name" => literal(value),
        _ => None,
    }
    .ok_or_else(|| {
        TypeError::NotComptime(
            "reflect[T].field_index[name]() takes one String parameter".to_string(),
        )
    })
}

fn no_such_reflection_method(subject: &str, method: &str) -> TypeError {
    TypeError::NoSuchMethod {
        object_type: format!("reflect[{subject}]"),
        method: method.to_string(),
    }
}

fn removed_field_type() -> TypeError {
    TypeError::NotComptime(
        "Reflected.field_type was removed; use Reflected.field[name]".to_string(),
    )
}

fn no_qualified_builtins() -> TypeError {
    TypeError::NotComptime(
        "reflect[T].name[qualified_builtins=…]() takes one keyword Bool parameter".to_string(),
    )
}
