//! Initializer lists: `{}`, `{a, b}`, and `{a, kw=b}` at the type their
//! context expects, upstream's initializer list emitted as the construction
//! `T(a, kw=b)` of that type; and the recording every sugar the checker spells as a
//! construction shares.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::KwArg;
use mojito_ast::call::CompileTimeParam;
use mojito_ast::lang_items::LangItem;
use mojito_checked::checked::CheckedNodeId;
use mojito_dialect::kgen::param::order::same;
use mojito_dialect::kgen::param::type_value::as_type;
use mojito_dialect::kgen::pog::DeclExtra;
use mojito_dialect::source_expr;

impl Checker<'_> {
    /// Type an initializer list or a display against the type its context
    /// expects: the `construction` of that type
    /// [`Self::display_construction`] spelled for it under an identity
    /// derived from the display's, checked as any construction is, so the
    /// display keeps the type its context sees while the construction keeps
    /// its own facts. The construction is what the display's consumer makes of it
    /// ([`Self::make_construction`]).
    ///
    /// A dictionary display whose `Dict` stores a callable key or value is
    /// rejected here: `Dict`'s literal constructor copies each entry, and
    /// the `copy()` of a function value in a generic body is the
    /// unsupported boundary R3043 owns.
    pub(super) fn infer_initializer_list(
        &self,
        expression: &Expr,
        construction: &Expr,
        expected: AstType,
        record: bool,
    ) -> Result<AstType, TypeError> {
        let ty = self.infer_with_expected(construction, expected, record)?;
        if let (ExprKind::BraceLit(entries), Some(components)) =
            (&expression.kind, ty.dict_elements(self.ctx))
            && entries.iter().any(|(_, value)| value.is_some())
        {
            for component in <[AstType; 2]>::from(components) {
                super::type_resolution::reject_stored_callable_type(
                    self.ctx,
                    component,
                    "a collection display element",
                )?;
            }
        }
        self.make_construction(expression, construction)?;
        Ok(ty)
    }

    /// `kind` as the construction spelled for the sugar `expression` (an
    /// initializer list, a scalar `range` call): its location, with every
    /// synthesized node (the call and its spelled parameter arguments, positional
    /// or by keyword, never the entries) numbered from the sugar's identity.
    ///
    /// Each distinct spelling has identities of its own, since a sugar's
    /// consumers and each candidate an overload set ranks construct it at their
    /// own types, as upstream's `InitializerUValue::emitAsCValue` emits a
    /// constructor call for each. One spelled again is the same construction, at
    /// the node that holds it.
    pub(super) fn derived_construction(&self, expression: &Expr, kind: ExprKind) -> Expr {
        self.distinct_construction(expression, kind, None)
    }

    /// The construction of `expected` upstream's parser emits for the
    /// display `expression` at it: a list display at a type that takes one
    /// ([`Self::list_literal_constructs`]) is `expected(a, b,
    /// __list_literal__=None)`; a dictionary display at any struct type is
    /// `expected([k…], [v…], __dict_literal__=None)`, its keys and values
    /// two list displays the call binds at its parameters; a set display at
    /// a type that takes one ([`Self::set_literal_constructs`]) is
    /// `expected(a, b, __set_literal__=None)`; and a brace initializer list
    /// at any other type is `expected(a, kw=b)`. An empty `{}` tries those
    /// in upstream's order: the dictionary call over two empty lists where
    /// that initializer's `where` clause holds
    /// ([`Self::dict_literal_constructs`]), then the set call, then the
    /// initializer list `expected()`. `None` for any other expression.
    ///
    /// A list display at a `List` or an `Array`, a dictionary display, and a
    /// set display bind the instance
    /// `expected` itself rather than a spelling of it, as upstream applies
    /// the contextual type value: a defaulted argument folded to a value
    /// (`Set`'s hasher) does not round-trip through its spelling.
    pub(super) fn display_construction(
        &self,
        expression: &Expr,
        expected: AstType,
    ) -> Option<Result<Expr, TypeError>> {
        let marker = |name: &str| KwArg {
            name: name.to_string(),
            value: spelled_node(
                expression,
                LITERAL_MARKER_ORDINAL,
                ExprKind::None,
                expression.span,
            ),
        };
        let (args, kwargs) = match &expression.kind {
            ExprKind::ListLit(values)
                if expected.list_element(self.ctx).is_some()
                    || expected.array_parts(self.ctx).is_some() =>
            {
                return Some(
                    self.instance_construction(
                        expression,
                        expected,
                        values.clone(),
                        vec![marker("__list_literal__")],
                    )
                    .ok_or_else(|| {
                        TypeError::InvariantViolation(format!(
                            "list display at '{}' has no construction",
                            expected.display(self.printer())
                        ))
                    }),
                );
            }
            ExprKind::ListLit(values) if self.list_literal_constructs(expected) => {
                (values.clone(), vec![marker("__list_literal__")])
            }
            ExprKind::InitializerList { args, kwargs } => (args.clone(), kwargs.clone()),
            ExprKind::BraceLit(entries)
                if expected.non_pointer_struct(self.ctx).is_some()
                    && entries.iter().all(|(_, value)| value.is_some())
                    && (!entries.is_empty() || self.dict_literal_constructs(expected)) =>
            {
                let list = |ordinal, values: Vec<Expr>| {
                    spelled_node(
                        expression,
                        ordinal,
                        ExprKind::ListLit(values),
                        expression.span,
                    )
                };
                let keys = entries.iter().map(|(key, _)| key.clone()).collect();
                let values = entries
                    .iter()
                    .filter_map(|(_, value)| value.clone())
                    .collect();
                return Some(
                    self.instance_construction(
                        expression,
                        expected,
                        vec![
                            list(DICT_KEYS_ORDINAL, keys),
                            list(DICT_VALUES_ORDINAL, values),
                        ],
                        vec![marker("__dict_literal__")],
                    )
                    .ok_or_else(|| {
                        TypeError::InvariantViolation(format!(
                            "dictionary display at '{}' has no construction",
                            expected.display(self.printer())
                        ))
                    }),
                );
            }
            ExprKind::BraceLit(entries) if entries.iter().all(|(_, value)| value.is_none()) => {
                let keys: Vec<Expr> = entries.iter().map(|(key, _)| key.clone()).collect();
                if self.set_literal_constructs(expected) {
                    let available = self
                        .literal_constructor(
                            expected,
                            mojito_symbol::symbol::is_set_literal_constructor,
                        )
                        .is_some_and(|(_, available)| available.is_ok());
                    let kwargs = if keys.is_empty() && !available {
                        Vec::new()
                    } else {
                        vec![marker("__set_literal__")]
                    };
                    return Some(
                        self.instance_construction(expression, expected, keys, kwargs)
                            .ok_or_else(|| {
                                TypeError::InvariantViolation(format!(
                                    "set display at '{}' has no construction",
                                    expected.display(self.printer())
                                ))
                            }),
                    );
                }
                // An empty `{}` whose dictionary literal initializer's
                // `where` clause fails is the initializer list `expected()`,
                // bound to the instance as the literal call would have been.
                if keys.is_empty()
                    && self
                        .literal_constructor(
                            expected,
                            mojito_symbol::symbol::is_dict_literal_constructor,
                        )
                        .is_some()
                {
                    return Some(
                        self.instance_construction(expression, expected, Vec::new(), Vec::new())
                            .ok_or_else(|| {
                                TypeError::InvariantViolation(format!(
                                    "empty brace at '{}' has no construction",
                                    expected.display(self.printer())
                                ))
                            }),
                    );
                }
                (keys, Vec::new())
            }
            _ => return None,
        };
        Some(self.initializer_list_construction(expression, args, kwargs, expected))
    }

    /// The construction `expected(entries...)` an initializer list or a
    /// slice literal stands for: a type parameter's own construction, a
    /// pack element's (`Self.Ts[i]()` / `Ts[i]()` over the element's pack
    /// and index), the closed type's spelling applied to the entries, or
    /// else the construction of the type itself
    /// ([`Self::instance_construction`]). The entries keep their
    /// identities; the construction and the spelled arguments take ones
    /// derived from the sugar's. A spelled construction's span names an
    /// instance in `spelled_instances` only when this spelling bound one,
    /// never one an earlier typing of the sugar at another type left there.
    pub(super) fn initializer_list_construction(
        &self,
        expression: &Expr,
        args: Vec<Expr>,
        kwargs: Vec<KwArg>,
        expected: AstType,
    ) -> Result<Expr, TypeError> {
        let unspellable = || {
            TypeError::Unsupported(format!(
                "cannot emit initializer list for '{}': the type has no construction to spell",
                expected.display(self.printer())
            ))
        };
        let kind = match expected {
            _ if let Some(binder) = expected.type_binder(self.ctx) => ExprKind::Call {
                name: binder.name,
                param_args: Vec::new(),
                args,
                kwargs,
            },
            _ if let Some((list, index)) = expected.pack_element(self.ctx)
                && let Some(reference) = list.decl_ref(self.ctx) =>
            {
                let pack = reference.name.trim_start_matches('*').to_string();
                let index = self
                    .pack_index_expression(index, expression.span)
                    .or_else(|| self.comptime_alias_spelling(index, expression.span))
                    .ok_or_else(unspellable)?;
                let own = declares_type_pack(self.ctx, &self.self_params, &pack);
                let callee = if own {
                    ExprKind::Member {
                        object: Box::new(Expr::new(
                            ExprKind::Identifier("Self".to_string()),
                            expression.span,
                        )),
                        field: pack,
                    }
                } else {
                    ExprKind::Identifier(pack)
                };
                // The callee is spelled under identities derived from the
                // sugar's, so every check of the sugar names one callee.
                let mut callee = Expr::new(callee, expression.span);
                callee.source.clone_from(&expression.source);
                mojito_ast::visit::walk_expr_mut(
                    &mut mojito_ast::visit::DerivedIdentities {
                        parent: mojito_common::token::SyntaxId::derived(
                            expression.syntax_id,
                            PACK_ELEMENT_CALLEE_ORDINAL,
                        ),
                        next: 0,
                    },
                    &mut callee,
                );
                ExprKind::Invoke {
                    callee: Box::new(callee),
                    param_args: vec![mojito_ast::ast::ParamArg::Value(index)],
                    args,
                    kwargs,
                }
            }
            // An origin argument has no source spelling of its own: the
            // construction binds it against the instance.
            _ if let Some(applied) = expected.non_pointer_struct(self.ctx)
                && applied
                    .args
                    .iter()
                    .any(|argument| matches!(argument, PayloadTyArg::Origin(_))) =>
            {
                return self
                    .instance_construction(expression, expected, args, kwargs)
                    .ok_or_else(unspellable);
            }
            _ => match source_expr::type_call_head(self.ctx, expected.0, expression.span) {
                Some((name, param_args)) => ExprKind::Call {
                    name,
                    param_args,
                    args,
                    kwargs,
                },
                None => {
                    return self
                        .instance_construction(expression, expected, args, kwargs)
                        .ok_or_else(unspellable);
                }
            },
        };
        Ok(self.derived_construction(expression, kind))
    }

    /// Bind the local `comptime name = value` as a type alias of `ty`: the
    /// name denotes the type wherever a type is read, and a call of it
    /// constructs `value` ([`Self::infer_type_alias_read`]).
    pub(super) fn bind_local_type_alias(
        &mut self,
        name: &str,
        ty: AstType,
        value: &Expr,
    ) -> Result<(), TypeError> {
        let empty = || TypeError::InvariantViolation("checker scope stack is empty".to_string());
        self.local_type_aliases
            .last_mut()
            .ok_or_else(empty)?
            .insert(name.to_string(), ty);
        self.local_type_alias_values
            .last_mut()
            .ok_or_else(empty)?
            .insert(name.to_string(), value.clone());
        Ok(())
    }

    /// Type an expression headed by a local or module type alias as the same
    /// expression over the alias's parameter expression, as upstream's name
    /// lookup reads the alias as its value. A call constructs the type: the
    /// alias's own application applied to the call's arguments (`S(2)` over
    /// `comptime S = Scalar[DType.float64]` is `Scalar[DType.float64](2)`),
    /// or, for an alias spelled otherwise (`Self.First`), the construction
    /// of the type it names. A static call, a member read, or an applied
    /// member through the alias is the type's (`Q.make()` over `comptime Q =
    /// P` is `P.make()`), as is one through a struct's `comptime` type
    /// member (`T[4].other.answer()`, `T[4].other(10)`). The checked arena
    /// hands the emitter the spelling in the expression's place. `None` when no
    /// type alias heads `expression`.
    pub(super) fn infer_type_alias_read(
        &self,
        expression: &Expr,
    ) -> Option<Result<AstType, TypeError>> {
        match &expression.kind {
            // `Self(...)`: the construction of the instance `Self` is bound
            // to, the struct over its own parameters.
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if name == "Self" && param_args.is_empty() && !self.binds(name) => {
                self.self_struct_owner()?;
                let self_ty = self.self_type()?;
                let construction =
                    self.instance_construction(expression, self_ty, args.clone(), kwargs.clone())?;
                Some(self.infer_spelled(expression, &construction))
            }
            // `Self` is bound already: a bracket on it is the pin's
            // "unexpected parameter".
            ExprKind::Call {
                name, param_args, ..
            } if name == "Self" && !self.binds(name) && self.self_ty.is_some() => {
                Some(Err(TypeError::WrongTypeArgCount {
                    name: name.clone(),
                    expected: 0,
                    got: param_args.len(),
                }))
            }
            // A call that leaves a partial alias's parameter unbound
            // constructs the alias's application with that slot a `_`
            // (`Scalar(True)` is `SIMD[_, length=1](True)`), which the
            // arguments bind as upstream's construction does.
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if self.generic_type_alias(name)
                && let Some((callee, param_args)) =
                    self.unbound_alias_application(name, param_args) =>
            {
                let construction = self.derived_construction(
                    expression,
                    ExprKind::Call {
                        name: callee,
                        param_args,
                        args: args.clone(),
                        kwargs: kwargs.clone(),
                    },
                );
                Some(self.infer_spelled(expression, &construction))
            }
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if param_args.is_empty() => self.type_alias_read(name).map(|(ty, value)| {
                self.alias_construction(expression, ty, value, args, kwargs)
                    .and_then(|construction| self.infer_spelled(expression, &construction))
            }),
            // A generic alias's application is the type it names
            // (`W[Int](8)` over `comptime W[T: AnyType] = Pt[T]` is
            // `Pt[Int](8)`).
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if self.generic_type_alias(name) => Some(
                self.applied_type(name, param_args)
                    .map(|(ty, _)| ty)
                    .and_then(|ty| {
                        let applied =
                            mojito_ast::ast::named_subscript(name, param_args, expression.span);
                        self.type_construction(expression, applied.as_ref(), ty, args, kwargs)
                            .and_then(|construction| self.infer_spelled(expression, &construction))
                    }),
            ),
            // A compile-time value's application that is a type constructs
            // it (`P[Int]()` over `comptime P = MkList`), as upstream calls
            // the type the subscript denotes.
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if let Some(ty) = self.value_application_type(name, param_args) => {
                Some(ty.and_then(|ty| {
                    self.type_construction(expression, None, ty, args, kwargs)
                        .and_then(|construction| self.infer_spelled(expression, &construction))
                }))
            }
            // A call of a struct's type member constructs the type it names
            // (`T[4].other(10)`).
            ExprKind::MethodCall {
                object,
                method,
                args,
                kwargs,
            } if let Some((ty, value)) = self.type_member_callee(object, method) => Some(
                self.alias_construction(expression, ty, &value, args, kwargs)
                    .and_then(|construction| self.infer_spelled(expression, &construction)),
            ),
            _ if let Some(head) = receiver_of(expression)
                && let Some(receiver) = self.alias_application_spelling(head) =>
            {
                Some(receiver.and_then(|receiver| {
                    let receiver = derived_receiver(expression, &receiver);
                    over_receiver(expression, |object| {
                        std::ptr::eq(object, head).then(|| receiver.clone())
                    })
                    .ok_or_else(|| {
                        TypeError::InvariantViolation("an alias receiver lost its read".to_string())
                    })
                    .and_then(|spelled| self.infer_spelled(expression, &spelled))
                }))
            }
            _ => {
                let spelled = over_receiver(expression, |object| match &object.kind {
                    ExprKind::Identifier(name) => {
                        Some(derived_receiver(expression, self.type_alias_read(name)?.1))
                    }
                    ExprKind::Member { .. } => self
                        .type_member_spelling(object)
                        .map(|spelling| derived_receiver(expression, &spelling)),
                    _ => None,
                })?;
                Some(self.infer_spelled(expression, &spelled))
            }
        }
    }

    /// Type a call of `type_of(operand)` as the construction of the type the
    /// call denotes, as upstream reads `type_of`'s result as that type
    /// (`type_of(v)(2)` over a `Float32` `v` is `SIMD[DType.float32,
    /// 1](2)`), and a receiver through it over a type parameter as that
    /// parameter's binder. The checked arena hands the emitter the
    /// spelling in the expression's place. Any other receiver is the type itself
    /// ([`Self::type_of_receiver`]). `None` when no `type_of` heads
    /// `expression`.
    pub(super) fn infer_type_of_read(
        &self,
        expression: &Expr,
    ) -> Option<Result<AstType, TypeError>> {
        if let ExprKind::Invoke {
            callee,
            param_args,
            args,
            kwargs,
        } = &expression.kind
            && param_args.is_empty()
            && is_type_of(callee)
        {
            return Some(
                self.denoted_type(callee, "a construction through 'type_of'")
                    .and_then(|ty| self.alias_construction(expression, ty, callee, args, kwargs))
                    .and_then(|construction| self.infer_spelled(expression, &construction)),
            );
        }
        let head = receiver_of(expression)?;
        if !is_type_of(head) {
            return None;
        }
        let ty = match self.denoted_type(head, "the receiver 'type_of'") {
            Ok(ty) => ty,
            Err(error) => return Some(Err(error)),
        };
        let receiver = derived_receiver(expression, &self.binder_spelling(ty, head.span)?);
        Some(
            over_receiver(expression, |object| {
                std::ptr::eq(object, head).then(|| receiver.clone())
            })
            .ok_or_else(|| {
                TypeError::InvariantViolation("a 'type_of' receiver lost its read".to_string())
            })
            .and_then(|spelled| self.infer_spelled(expression, &spelled)),
        )
    }

    /// The type `object` denotes when it is `type_of(operand)`: a receiver
    /// bound to the type value itself, on which upstream looks a member up.
    /// `None` for any other expression.
    pub(super) fn type_of_receiver(&self, object: &Expr) -> Option<Result<AstType, TypeError>> {
        is_type_of(object).then(|| self.denoted_type(object, "the receiver 'type_of'"))
    }

    /// The construction a call through `type_of(operand)` spells (`type_of(
    /// exp)()` over `exp: IntLiteral[_]` is `IntLiteral[exp's value]()`),
    /// as [`Self::infer_type_of_read`] types it at run time and upstream
    /// reads `type_of`'s result as that type in a parameter expression too.
    /// `None` for any other expression.
    pub(super) fn type_of_construction(&self, expression: &Expr) -> Option<Expr> {
        let ExprKind::Invoke {
            callee,
            param_args,
            args,
            kwargs,
        } = &expression.kind
        else {
            return None;
        };
        if !param_args.is_empty() || !is_type_of(callee) {
            return None;
        }
        let ty = self
            .denoted_type(callee, "a construction through 'type_of'")
            .ok()?;
        self.alias_construction(expression, ty, callee, args, kwargs)
            .ok()
    }

    /// The construction a call of a struct's `comptime` type member spells
    /// (`T.four()` over `comptime four = T[n=4]` is `T[n=4]()`), as
    /// [`Self::infer_type_alias_read`] types it. `None` for any other
    /// expression.
    pub(super) fn type_member_construction(&self, expression: &Expr) -> Option<Expr> {
        let ExprKind::MethodCall {
            object,
            method,
            args,
            kwargs,
        } = &expression.kind
        else {
            return None;
        };
        let (ty, value) = self.type_member_callee(object, method)?;
        self.alias_construction(expression, ty, &value, args, kwargs)
            .ok()
    }

    /// The struct the enclosing declaration's `Self` is bound to. `None`
    /// outside a struct.
    pub(super) fn self_struct_owner(&self) -> Option<String> {
        let instance = self.self_type()?.dyn_cast::<StructType>(self.ctx)?;
        let owner = &instance.symbol;
        self.structs.contains_key(owner).then(|| owner.clone())
    }

    /// Record that the sugar `expression` checked as `construction`: its record
    /// names the construction's node, which the checked arena hands the
    /// emitter in the sugar's place, and whose type the sugar answers with
    /// ([`Self::type_at`]).
    pub(super) fn record_spelled_construction(
        &self,
        expression: &Expr,
        construction: &Expr,
    ) -> Result<(), TypeError> {
        let node = self.enter_construction(construction)?;
        // The construction is the sugar's one operation record.
        let mut record = self.record_at(expression.source_span());
        record.clear_operation_record();
        record.construction = None;
        record.spelled_construction = Some(node);
        drop(record);
        self.settle_use(&expression.source_span());
        Ok(())
    }

    /// Record `construction` as what the consumer of `expression` makes of it,
    /// at the type it takes the value at
    /// ([`ValueUse::construction`](mojito_checked::emitted::ValueUse::construction)):
    /// the value's type is the construction's ([`Self::type_at`]), and nothing is
    /// written back to `expression`.
    pub(super) fn make_construction(
        &self,
        expression: &Expr,
        construction: &Expr,
    ) -> Result<(), TypeError> {
        let node = self.enter_construction(construction)?;
        let at = expression.source_span();
        self.use_at(at.clone()).construction = Some(node);
        self.settle_use(&at);
        Ok(())
    }

    /// The construction the checker spelled for the sugar `expression`, in the
    /// sugar's own check or as its consumer's, when it spelled one: the
    /// expression is that construction for places and borrows as for lowering.
    pub(super) fn spelled_construction(&self, expression: &Expr) -> Option<Expr> {
        self.emitter
            .borrow()
            .construction(&expression.source_span())
            .cloned()
    }

    /// Whether `name` names a module `comptime` alias of a type over its
    /// own parameters (`comptime W[T: AnyType] = Pt[T]`, the partially
    /// bound `comptime Bytes = SIMD[DType.uint8, _]`), which a binding or a
    /// type parameter does not shadow.
    pub(super) fn generic_type_alias(&self, name: &str) -> bool {
        !self.binds(name)
            && !self
                .param_scopes
                .borrow()
                .types
                .iter()
                .any(|scope| scope.contains_key(name))
            && !self
                .local_type_aliases
                .iter()
                .any(|scope| scope.contains_key(name))
            && self
                .comptime_aliases
                .get(self.ctx, name)
                .is_some_and(|alias| {
                    !alias.params.is_empty(self.ctx) && matches!(alias.body, AliasBody::Type(_))
                })
    }

    /// The construction of `expected` from `receiver`, of type `actual`,
    /// when `actual` converts to `expected` implicitly, as upstream converts
    /// the argument a type-receiver call (`Float64.__int__(2.5)`) passes to
    /// `self`: `receiver` checks as that construction over a copy of itself
    /// under derived identities, which the call dispatches on. `None` when
    /// no implicit conversion applies.
    pub(super) fn converted_receiver(
        &self,
        receiver: &Expr,
        actual: AstType,
        expected: AstType,
    ) -> Result<Option<Expr>, TypeError> {
        if !self.value_coerces(actual, expected)
            && self
                .implicit_conversion_constructor(actual, expected)?
                .is_none()
        {
            return Ok(None);
        }
        let operand = *derived_receiver(receiver, receiver);
        let construction =
            self.initializer_list_construction(receiver, vec![operand], Vec::new(), expected)?;
        self.infer(&construction)?;
        self.make_construction(receiver, &construction)?;
        Ok(Some(construction))
    }

    /// The type the type alias `name` names, and the parameter expression
    /// it was bound to: a local alias, or else a zero-parameter module
    /// alias of a type. `None` when `name` names neither, or a binding or a
    /// type parameter shadows it.
    fn type_alias_read(&self, name: &str) -> Option<(AstType, &Expr)> {
        if self.binds(name) {
            return None;
        }
        let Some(scope) = self
            .local_type_aliases
            .iter()
            .rposition(|scope| scope.contains_key(name))
        else {
            return self
                .comptime_aliases
                .get(self.ctx, name)
                .filter(|alias| alias.params.is_empty(self.ctx))
                .and_then(|alias| match &alias.body {
                    AliasBody::Type(ty) => Some((*ty, &alias.value)),
                    AliasBody::Predicate(_)
                    | AliasBody::Value(_)
                    | AliasBody::Generator
                    | AliasBody::OriginValue => None,
                });
        };
        Some((
            *self.local_type_aliases[scope].get(name)?,
            self.local_type_alias_values[scope].get(name)?,
        ))
    }

    /// The type a call's head `name[param_args]` denotes when `name` is a
    /// compile-time value (a `comptime` binding of a generator, or a
    /// generator parameter) rather than a struct or a binding, as
    /// upstream's `emitExprType` reads the subscript. `None` when `name` is
    /// no such value or its application is a value.
    fn value_application_type(
        &self,
        name: &str,
        param_args: &[mojito_ast::ast::ParamArg],
    ) -> Option<Result<AstType, TypeError>> {
        // An enum's storage is the compiler's intrinsic, constructed by its
        // own rule (`__EnumStorage[...](payload, index=i)`).
        // The literal families' lang items (`List`, `Set`, `Dict`, `Tuple`)
        // name types the resolver applies itself, never a value.
        if param_args.is_empty()
            || name == mojito_dialect::library_names::ENUM_STORAGE_TYPE_NAME
            || LangItem::of_linked(name).is_some_and(|item| {
                matches!(
                    item,
                    LangItem::List | LangItem::Set | LangItem::Dict | LangItem::Tuple
                )
            })
            || self.lookup_value(name).is_some_and(|value| {
                value
                    .ty()
                    .is_none_or(|ty| ty.value_generator(self.ctx).is_none())
            })
            || self.structs.contains_key(name)
            || self
                .compile_dependent_ct_expr(&Expr::new(
                    ExprKind::Identifier(name.to_string()),
                    mojito_common::token::Span::default(),
                ))
                .is_err()
        {
            return None;
        }
        match self.value_headed_type(name, param_args) {
            Err(TypeError::TypeMismatch { expected, .. }) if expected == "a type" => None,
            denoted => Some(denoted),
        }
    }

    /// The application the generic alias `name` names under `param_args`
    /// when they leave one of its parameters unbound (none spelled, or a
    /// `_`): the alias's own application with each parameter it applies
    /// bare spelled as its argument, its default as written where the list
    /// leaves a defaulted one unbound, or a `_` where the list leaves it
    /// open. An infer-only binder (`$_mlir_origin_o` ahead of `o:
    /// ImmOrigin`) has no slot of its own: its sibling's argument
    /// determines it. `None` when the list binds every parameter, or the
    /// alias applies a parameter other than bare.
    fn unbound_alias_application(
        &self,
        name: &str,
        param_args: &[mojito_ast::ast::ParamArg],
    ) -> Option<(String, Vec<mojito_ast::ast::ParamArg>)> {
        use mojito_ast::ast::ParamArg;
        let alias = self.comptime_aliases.get(self.ctx, name)?;
        let (callee, applied) = alias.value.bracket_application()?;
        let params = alias.params.generator(self.ctx);
        let declared = DeclaredParams::new(self.ctx, &params);
        let params = declared.params();
        let unbound = mojito_ast::call::bracket_unbound_slots(params, param_args).ok()?;
        let keywords = mojito_ast::call::bracket_keywords(&param_args[..unbound.listed]);
        let slots = mojito_ast::call::match_parameter_slots(params, &keywords).ok()?;
        let mut fills: Vec<Option<ParamArg>> = vec![None; params.len()];
        for (position, (argument, slot)) in param_args.iter().zip(slots).enumerate() {
            if unbound.kept.contains(&position) {
                fills[slot] = Some(match argument {
                    ParamArg::Named { value, .. } => (**value).clone(),
                    positional @ ParamArg::Value(_) => positional.clone(),
                });
            }
        }
        let span = alias.value.span;
        let mut open = false;
        for (fill, param) in fills.iter_mut().zip(params) {
            if fill.is_some() || param.infer_only() {
                continue;
            }
            let default = (!matches!(param.pog.default, PogDefault::Absent)).then(|| {
                alias
                    .source_defaults
                    .iter()
                    .find(|(binder, _)| *binder == param.pog.name)
                    .map(|(_, default)| default.clone())
            });
            let spelled = if let Some(default) = default {
                default?
            } else {
                open = true;
                Expr::new(ExprKind::Identifier("_".to_string()), span)
            };
            *fill = Some(ParamArg::Value(spelled));
        }
        if !open {
            return None;
        }
        let spelled = |argument: &ParamArg| match argument {
            ParamArg::Value(Expr {
                kind: ExprKind::Identifier(binder),
                ..
            }) => (params.iter())
                .position(|param| param.pog.name == *binder)
                .and_then(|index| fills[index].clone()),
            _ => None,
        };
        let mut applied_binders = 0;
        let param_args = applied
            .iter()
            .map(|argument| match argument {
                ParamArg::Named { name, value } => match spelled(value) {
                    Some(value) => {
                        applied_binders += 1;
                        ParamArg::Named {
                            name: name.clone(),
                            value: Box::new(value),
                        }
                    }
                    None => argument.clone(),
                },
                positional @ ParamArg::Value(_) => spelled(positional).map_or_else(
                    || positional.clone(),
                    |value| {
                        applied_binders += 1;
                        value
                    },
                ),
            })
            .collect();
        let slotted = params.iter().filter(|param| !param.infer_only()).count();
        (applied_binders == slotted).then(|| (callee.to_string(), param_args))
    }

    /// The spelling of the type `object` names when it applies a generic
    /// type alias (`V[7]` over `comptime V[k: Int] = W[k]` is `W[7]`), the
    /// receiver a static call or member read through it reads. `None` when
    /// `object` applies no such alias, or names a `SIMD` instance, whose
    /// spelling is an alias read through this one again (`Scalar[DType.int8]`
    /// spells `Int8`) and whose members the member read types itself
    /// (`Scalar[dtype].min`), or a type with no source spelling.
    fn alias_application_spelling(&self, object: &Expr) -> Option<Result<Expr, TypeError>> {
        let (name, param_args) = object.bracket_application()?;
        if !self.generic_type_alias(name) {
            return None;
        }
        let ty = match self.applied_type(name, &param_args).map(|(ty, _)| ty) {
            Ok(ty) if ty.is_simd(self.ctx) => return None,
            Ok(ty) => ty,
            Err(error) => return Some(Err(error)),
        };
        self.type_source(ty, object.span)
            .map(|spelled| self.keyword_spelling(spelled))
            .or_else(|| self.binder_spelling(ty, object.span))
            .map(Ok)
    }

    /// The construction of the `SIMD` instance `ty` a call through an
    /// alias names (`Int(x)`, `Scalar[dt](x)`, `Bytes[4](…)`): `SIMD`'s own
    /// construction bound to the instance, never the alias's spelling again,
    /// since `Scalar` and the sized aliases are aliases of `SIMD` whose
    /// spellings read one another.
    fn simd_instance_construction(
        &self,
        expression: &Expr,
        ty: AstType,
        args: &[Expr],
        kwargs: &[KwArg],
    ) -> Result<Expr, TypeError> {
        self.instance_construction(expression, ty, args.to_vec(), kwargs.to_vec())
            .ok_or_else(|| {
                TypeError::InvariantViolation(format!(
                    "'{}' lost its construction",
                    self.spelled_type(ty)
                ))
            })
    }

    /// The construction of `ty`, the type an application `applied` names,
    /// with a call's arguments: a struct over a raw parameter list by
    /// keyword ([`Self::raw_list_spelling`]), a `SIMD` instance as `SIMD`'s
    /// own construction ([`Self::simd_instance_construction`]), and any
    /// other type as an initializer list at it constructs.
    fn type_construction(
        &self,
        expression: &Expr,
        applied: Option<&Expr>,
        ty: AstType,
        args: &[Expr],
        kwargs: &[KwArg],
    ) -> Result<Expr, TypeError> {
        if ty.is_simd(self.ctx) {
            return self.simd_instance_construction(expression, ty, args, kwargs);
        }
        if let Some((name, param_args)) =
            applied.and_then(|applied| self.raw_list_spelling(applied, ty))
        {
            return Ok(self.derived_construction(
                expression,
                ExprKind::Call {
                    name,
                    param_args,
                    args: args.to_vec(),
                    kwargs: kwargs.to_vec(),
                },
            ));
        }
        self.initializer_list_construction(expression, args.to_vec(), kwargs.to_vec(), ty)
    }

    /// The spelling of the type `object` reads when it names a struct's
    /// closed `comptime` type member ([`Self::type_member_read`]): inside
    /// the struct, the member's own spelling over `Self`; through a spelled
    /// struct, the type the member resolves to there, or the member's
    /// spelling at the receiver ([`self_at_receiver`]) when that type has no
    /// source spelling. `None` when `object` names no such member.
    fn type_member_spelling(&self, object: &Expr) -> Option<Expr> {
        let (receiver, member) = self.type_member_read(object)?;
        if receiver.is_self_annotation() {
            return type_spelling_at(member?, object.span);
        }
        let ty = self.emit_expr_type(object).ok()?;
        if let Some(spelled) = self.type_source(ty, object.span) {
            return Some(self.keyword_spelling(spelled));
        }
        // A type with no closed spelling — an argument applying a function
        // (`T[n=f()]`), or one still a parameter expression (`T[t]`) — is
        // the member's own spelling with `Self` bound to the receiver, as
        // upstream substitutes the member's value at the instance.
        let spelled = type_spelling_at(member?, object.span)?;
        if !reads_self(&spelled) {
            return Some(spelled);
        }
        self_at_receiver(spelled, receiver)
    }

    /// The expression spelling the closed type `ty`
    /// ([`source_expr::type_expr`]).
    fn type_source(&self, ty: AstType, span: mojito_common::token::Span) -> Option<Expr> {
        source_expr::type_expr(self.ctx, ty.0, span)
    }

    /// `spelling` with each bracket argument of an infer-only struct
    /// parameter (`CompilationTarget[_mlir_value=…]`) passed by keyword,
    /// since no position binds it.
    fn keyword_spelling(&self, spelling: Expr) -> Expr {
        let Some((name, arguments)) = spelling.bracket_application() else {
            return spelling;
        };
        let Some(info) = self.structs.get(self.ctx, name) else {
            return spelling;
        };
        let params = info.params.generator(self.ctx);
        let declared = DeclaredParams::new(self.ctx, &params);
        let mut declared = declared.arguments_params();
        let arguments: Vec<_> = arguments
            .iter()
            .cloned()
            .map(|argument| match declared.next() {
                Some(param) if param.infer_only() => mojito_ast::ast::ParamArg::Named {
                    name: param.pog.name.clone(),
                    value: Box::new(argument),
                },
                _ => argument,
            })
            .collect();
        mojito_ast::ast::named_subscript(name, &arguments, spelling.span).unwrap_or(spelling)
    }

    /// The type a call of `object.member` constructs when `member` is a
    /// closed `comptime` type member of the struct `object` spells, beside
    /// that type's spelling ([`Self::type_member_spelling`]).
    fn type_member_callee(&self, object: &Expr, member: &str) -> Option<(AstType, Expr)> {
        let read = Expr::new(
            ExprKind::Member {
                object: Box::new(object.clone()),
                field: member.to_string(),
            },
            object.span,
        );
        self.type_member_read(&read)?;
        Some((
            self.emit_expr_type(&read).ok()?,
            self.type_member_spelling(&read)?,
        ))
    }

    /// The receiver of `object` when it names a struct's closed `comptime`
    /// type member (`T[4].other`, `Self.current`), beside the member's own
    /// spelling over `Self` when it has one, as upstream's name lookup reads
    /// the member as its value. The receiver roots at a name that resolves
    /// to no binding ([`Self::may_denote_type`]), whatever its case. `None`
    /// when `object` names no such member.
    fn type_member_read<'e>(&'e self, object: &'e Expr) -> Option<(&'e Expr, Option<&'e Expr>)> {
        let ExprKind::Member {
            object: inner,
            field,
        } = &object.kind
        else {
            return None;
        };
        let owner = if inner.is_self_annotation() {
            self.self_ty?
        } else if self.may_denote_type(inner) {
            // A bare parametric struct's member is read through its
            // unbound generator, as a type member read's base is.
            self.member_base(inner).ok()?.0
        } else {
            return None;
        };
        let applied = self.nominal_struct(owner)?;
        let info = self.structs.get(self.ctx, &applied.symbol)?;
        if info.methods.contains_key(field)
            || info
                .associated
                .get(field)
                .is_none_or(|member| as_type(self.ctx, member.key()).is_none())
        {
            return None;
        }
        Some((inner, info.associated_spellings.get(field)))
    }

    /// The construction a call of a type alias of `ty`, bound to `value`,
    /// spells with the call's arguments ([`Self::infer_type_alias_read`]):
    /// the alias's application applied to them, or a `SIMD` instance's own
    /// construction ([`Self::simd_instance_construction`]).
    fn alias_construction(
        &self,
        expression: &Expr,
        ty: AstType,
        value: &Expr,
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<Expr, TypeError> {
        if ty.is_simd(self.ctx) {
            return self.simd_instance_construction(expression, ty, args, kwargs);
        }
        // The alias's application is read again under identities derived
        // from the call's, as a receiver through the alias is.
        let mut applied = value.clone();
        applied.source.clone_from(&expression.source);
        mojito_ast::visit::walk_expr_mut(
            &mut mojito_ast::visit::DerivedIdentities {
                parent: expression.syntax_id,
                next: 2,
            },
            &mut applied,
        );
        if let Some((name, param_args)) = self.raw_list_spelling(&applied, ty) {
            return Ok(self.derived_construction(
                expression,
                ExprKind::Call {
                    name,
                    param_args,
                    args: args.to_vec(),
                    kwargs: kwargs.to_vec(),
                },
            ));
        }
        let Some((callee, param_args)) = alias_application(&applied) else {
            return self.initializer_list_construction(
                expression,
                args.to_vec(),
                kwargs.to_vec(),
                ty,
            );
        };
        Ok(self.derived_construction(
            expression,
            ExprKind::Call {
                name: callee,
                param_args,
                args: args.to_vec(),
                kwargs: kwargs.to_vec(),
            },
        ))
    }

    /// Type a construction through a struct's parameterized type member
    /// (`S[Int].Of[Bool](3, 4)`, `ParameterList.of[4, 5]()`) as the
    /// construction of the type the member names, as upstream reads the
    /// member as its value: the type's spelling applied to the call's
    /// arguments. A struct over a raw parameter list, which has no source
    /// spelling, spells each parameter by keyword, a type as itself and a
    /// value read off the member's application (`ParameterList[T=Int,
    /// values=ParameterList.of[4, 5].values]`). An applied `__init__` member
    /// (`Q.__init__[7]()`) is the explicit initializer call
    /// [`Self::infer_initializer_call`] spells. `None` when the callee names
    /// neither.
    pub(super) fn infer_type_member_construction(
        &self,
        expression: &Expr,
        callee: &Expr,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Option<Result<AstType, TypeError>> {
        let ExprKind::Member { object, field } = &callee.kind else {
            return None;
        };
        if let Some(construction) =
            self.infer_initializer_call(expression, (object, field), param_args, args, kwargs)
        {
            return Some(construction);
        }
        let self_ty = self.self_type();
        let instance = self_ty.and_then(|ty| ty.dyn_cast::<StructType>(self.ctx));
        let owner = if object.is_self_annotation() {
            // `Self._T[w](v)`: the enclosing struct's own member.
            if self.binds("Self") {
                return None;
            }
            instance.as_ref()?.symbol.as_str()
        } else {
            object
                .identifier()
                .or_else(|| object.bracket_application().map(|(name, _)| name))
                .filter(|name| !self.binds(name))?
        };
        let owner = self.structs.get(self.ctx, owner)?;
        if !owner.parameterized_associated.contains_key(field) || owner.methods.contains_key(field)
        {
            return None;
        }
        let applied = member_application(callee, param_args);
        let construction = self
            .member_type(object, field, param_args)
            .and_then(|ty| self.type_construction(expression, applied.as_ref(), ty, args, kwargs));
        Some(construction.and_then(|construction| self.infer_spelled(expression, &construction)))
    }

    /// Type `Self.<alias>(args)`, a construction through a type alias the
    /// enclosing struct declares (`Self._Mask(mlir_value=v)`), as the
    /// construction of the type the alias spells. `None` when `alias` is no
    /// such member.
    pub(super) fn infer_self_alias_construction(
        &self,
        expression: &Expr,
        alias: &str,
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Option<Result<AstType, TypeError>> {
        let owner = self.self_type()?.dyn_cast::<StructType>(self.ctx)?;
        let info = self.structs.get(self.ctx, &owner.symbol)?;
        if info.methods.contains_key(alias) {
            return None;
        }
        let spelling = info.associated_spellings.get(alias)?;
        let (name, param_args) = match &spelling.kind {
            ExprKind::Identifier(name) if name != "Self" => (name.clone(), Vec::new()),
            _ => spelling
                .bracket_application()
                .filter(|(name, _)| *name != "__mlir_attr")
                .map(|(name, args)| (name.to_string(), args.into_owned()))?,
        };
        let construction = self.derived_construction(
            expression,
            ExprKind::Call {
                name,
                param_args,
                args: args.to_vec(),
                kwargs: kwargs.to_vec(),
            },
        );
        Some(self.infer_spelled(expression, &construction))
    }

    /// Type `T[ps].__init__[ks](args)`, an explicit call of a type's
    /// initializer, as the construction `T[ps](args)` it is: upstream
    /// resolves every construction through the type's `__init__` member, so
    /// both spellings select among the same overloads. The type's bracket
    /// `[ps]` stays the construction's; the initializer's own `[ks]` rides
    /// beside it, by the spelled call, to the selected overload's own
    /// parameters. The receiver is a struct name, its application
    /// (`S[2].__init__(x)`), `Self`, or a type parameter, never a binding.
    /// `None` when `member` is no `__init__` or the receiver spells no such
    /// type.
    pub(super) fn infer_initializer_call(
        &self,
        expression: &Expr,
        (object, member): (&Expr, &str),
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[KwArg],
    ) -> Option<Result<AstType, TypeError>> {
        if member != "__init__" {
            return None;
        }
        let (name, struct_args) = match &object.kind {
            ExprKind::Identifier(name) => (name.as_str(), Vec::new()),
            _ => object
                .bracket_application()
                .map(|(name, args)| (name, args.into_owned()))?,
        };
        if self.binds(name) {
            return None;
        }
        if !self
            .param_scopes
            .borrow()
            .types
            .iter()
            .any(|scope| scope.contains_key(name))
        {
            if name == "Self" {
                let owner = self.self_type()?.dyn_cast::<StructType>(self.ctx)?;
                self.structs.get(self.ctx, &owner.symbol)?;
            } else {
                self.structs.get(self.ctx, name)?;
            }
        }
        let construction = self.derived_construction(
            expression,
            ExprKind::Call {
                name: name.to_string(),
                param_args: struct_args,
                args: args.to_vec(),
                kwargs: kwargs.to_vec(),
            },
        );
        if param_args.is_empty() {
            return Some(self.infer_spelled(expression, &construction));
        }
        let span = construction.source_span();
        self.spelled_initializer_args
            .borrow_mut()
            .insert(span.clone(), (param_args.to_vec(), std::rc::Rc::default()));
        let constructed = self.infer_spelled(expression, &construction);
        let bound = self
            .spelled_initializer_args
            .borrow()
            .get(&span)
            .is_some_and(|(_, bound)| bound.get());
        Some(constructed.and_then(|ty| {
            if bound {
                Ok(ty)
            } else {
                Err(TypeError::Unsupported(format!(
                    "explicit parameters on '{name}.__init__': only a struct's declared \
                     initializer binds them, not a type parameter's construction (R283)"
                )))
            }
        }))
    }

    /// The keyword spelling of `ty`, a struct over a raw parameter list
    /// that the type member application `applied` names
    /// (`ParameterList.of[4, 5]`): a type parameter as its type, a value
    /// parameter read off the application. `None` for any other type.
    fn raw_list_spelling(
        &self,
        applied: &Expr,
        ty: AstType,
    ) -> Option<(String, Vec<mojito_ast::ast::ParamArg>)> {
        use mojito_ast::ast::ParamArg;
        let instance = ty.non_pointer_struct(self.ctx)?;
        let info = self.structs.get(self.ctx, instance.symbol.as_str())?;
        let params = info.params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let declared = params.argument_view();
        let arguments = &*params.view(&instance.args);
        let raw = (declared.params().iter()).any(|param| {
            param.is_value()
                && !param.is_variadic()
                && (AstType(param.input).param_list_element(self.ctx)).is_some()
        });
        if !raw || declared.params().len() != arguments.len() {
            return None;
        }
        let spelled = (declared.aligned(arguments).into_iter())
            .map(|(param, argument)| {
                let value = match (param.decl, argument) {
                    (_, PayloadTyArg::Origin(_)) => return None,
                    _ if param.is_variadic() => return None,
                    (DeclExtra::Type { .. }, PayloadTyArg::Ty(ty)) => {
                        ParamArg::Value(source_expr::type_operand(self.ctx, *ty, applied.span)?)
                    }
                    _ => ParamArg::Value(Expr::new(
                        ExprKind::Member {
                            object: Box::new(applied.clone()),
                            field: param.pog.name.clone(),
                        },
                        applied.span,
                    )),
                };
                Some(ParamArg::Named {
                    name: param.pog.name.clone(),
                    value: Box::new(value),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some((instance.symbol.clone(), spelled))
    }

    /// Type `spelled`, the expression the checker spelled for `expression`,
    /// and record it in `expression`'s place. An initializer's own list
    /// spelled for `expression` stays the re-spelled construction's.
    pub(super) fn infer_spelled(
        &self,
        expression: &Expr,
        spelled: &Expr,
    ) -> Result<AstType, TypeError> {
        let initializer_args = self
            .spelled_initializer_args
            .borrow()
            .get(&expression.source_span())
            .cloned();
        if let Some(initializer_args) = initializer_args {
            self.spelled_initializer_args
                .borrow_mut()
                .insert(spelled.source_span(), initializer_args);
        }
        let ty = self.infer(spelled)?;
        self.record_spelled_construction(expression, spelled)?;
        Ok(ty)
    }

    /// A read of the binder of `ty`, a type parameter in scope: `Self.T`
    /// for the struct's own, `T` (or the pack `Ts`) for the declaration's.
    /// `None` for any other type.
    fn binder_spelling(&self, ty: AstType, at: mojito_common::token::Span) -> Option<Expr> {
        let binder = ty.type_binder(self.ctx)?;
        let name = binder.name.clone();
        let own = self.self_params.generator(self.ctx);
        let own = DeclaredParams::new(self.ctx, &own);
        if (own.params().iter())
            .any(|param| matches!(param.decl, DeclExtra::Type { .. }) && param.is(&binder))
        {
            return Some(Expr::new(
                ExprKind::Member {
                    object: Box::new(Expr::new(ExprKind::Identifier("Self".to_string()), at)),
                    field: name,
                },
                at,
            ));
        }
        self.param_scopes
            .borrow()
            .types
            .iter()
            .rev()
            .find_map(|scope| {
                scope
                    .get(&name)
                    .or_else(|| scope.get(name.trim_start_matches('*')))
            })
            .filter(|scoped| {
                let scoped = scoped.type_binder(self.ctx);
                scoped.is_some_and(|scoped| {
                    (&scoped.owner, scoped.slot) == (&binder.owner, binder.slot)
                })
            })
            .map(|_| Expr::new(ExprKind::Identifier(name), at))
    }

    /// The construction of `instance`, a type no source spelling names
    /// (`It[T]`, `Scalar[dt]`, a `TypeList` over a raw list), from `args`:
    /// the struct's call, bound to the instance it constructs, as upstream
    /// constructs the contextual type itself. `None` for a type that is no
    /// struct.
    pub(super) fn instance_construction(
        &self,
        expression: &Expr,
        instance: AstType,
        args: Vec<Expr>,
        kwargs: Vec<KwArg>,
    ) -> Option<Expr> {
        let ctx = &*self.ctx;
        let name = if let Some(applied) = instance.non_pointer_struct(ctx) {
            applied.symbol.clone()
        } else if instance.is_simd(ctx) {
            LangItem::Simd.linked().to_string()
        } else if instance.is_string_literal(ctx) {
            LangItem::StringLiteral.linked().to_string()
        } else if instance.is_int_literal(ctx) {
            LangItem::IntLiteral.linked().to_string()
        } else if instance.is_float_literal(ctx) {
            LangItem::FloatLiteral.linked().to_string()
        } else if instance.expression(ctx).is_some() {
            instance.display(self.printer()).to_string()
        } else if instance.is_pointer(ctx) {
            LangItem::Pointer.linked().to_string()
        } else {
            return None;
        };
        let kind = ExprKind::Call {
            name,
            param_args: Vec::new(),
            args,
            kwargs,
        };
        Some(self.distinct_construction(expression, kind, Some(instance)))
    }

    /// The source spelling of a pack element's index that is still a parameter
    /// expression: a binder in scope (`i`) or a closed integer.
    fn pack_index_expression(
        &self,
        index: ParamKey,
        span: mojito_common::token::Span,
    ) -> Option<Expr> {
        if let Some(binder) = index.decl_ref(self.ctx) {
            return Some(Expr::new(ExprKind::Identifier(binder.name.clone()), span));
        }
        (index.as_integer(self.ctx)).map(|index| Expr::new(ExprKind::Int(index), span))
    }

    /// The name of the innermost local `comptime` binding that denotes
    /// `index` (the variable a `comptime for` over an iterator aliases to
    /// its element), spelled as a read of it.
    fn comptime_alias_spelling(
        &self,
        index: ParamKey,
        span: mojito_common::token::Span,
    ) -> Option<Expr> {
        self.local_comptime_parameters
            .iter()
            .rev()
            .find_map(|scope| {
                scope
                    .iter()
                    .find_map(|(name, (_, held))| same(self.ctx, *held, index).then_some(name))
            })
            .map(|name| Expr::new(ExprKind::Identifier(name.clone()), span))
    }

    /// [`Self::derived_construction`], of `instance` where no source spelling
    /// names the type ([`Self::spelled_instances`]). A probe keeps the
    /// spellings made in it, so that each one's identity is the same after.
    fn distinct_construction(
        &self,
        expression: &Expr,
        kind: ExprKind,
        instance: Option<AstType>,
    ) -> Expr {
        let construction = spelled_node(expression, 0, kind, expression.span);
        let spelling = (construction, instance.map(|instance| instance.0));
        let position = {
            let mut spellings = self.spellings.borrow_mut();
            let made = spellings.entry(expression.source_span()).or_default();
            let held = made.iter().position(|held| *held == spelling);
            held.unwrap_or_else(|| {
                made.push(spelling.clone());
                made.len() - 1
            })
        };
        // The first spelling's identities are the sugar's own.
        let parent = match u32::try_from(position).expect("a sugar has few spellings") {
            0 => expression.syntax_id,
            position => SyntaxId::derived(
                SyntaxId::derived(expression.syntax_id, SPELLING_ORDINAL),
                position,
            ),
        };
        let construction = numbered(spelling.0, parent);
        if let Some(instance) = instance {
            self.spelled_instances
                .borrow_mut()
                .insert(construction.source_span(), instance);
        }
        construction
    }

    /// The node `construction` is emitted at.
    fn enter_construction(&self, construction: &Expr) -> Result<CheckedNodeId, TypeError> {
        let node = self.emitter.borrow_mut().enter_construction(construction);
        node.ok_or_else(|| {
            TypeError::InvariantViolation("a spelled construction has no node".into())
        })
    }
}

/// A node the checker synthesizes for the sugar `expression`'s construction:
/// at `span`, in the sugar's source, under the identity `ordinal` derived
/// from the sugar's. Ordinal 0 is the construction itself.
pub(super) fn spelled_node(
    expression: &Expr,
    ordinal: u32,
    kind: ExprKind,
    span: mojito_common::token::Span,
) -> Expr {
    Expr {
        kind,
        span,
        source: expression.source.clone(),
        syntax_id: mojito_common::token::SyntaxId::derived(expression.syntax_id, ordinal),
    }
}

/// `construction` with its synthesized nodes numbered from the identity `parent`:
/// the call, then its spelled parameter arguments.
fn numbered(mut construction: Expr, parent: SyntaxId) -> Expr {
    construction.syntax_id = SyntaxId::derived(parent, 0);
    let source = construction.source.clone();
    let mut identities = mojito_ast::visit::DerivedIdentities { parent, next: 1 };
    let synthesized: Vec<&mut Expr> = match &mut construction.kind {
        ExprKind::Call { param_args, .. } | ExprKind::Invoke { param_args, .. } => {
            param_args.iter_mut().map(spelled_argument_value).collect()
        }
        _ => Vec::new(),
    };
    for value in synthesized {
        value.source.clone_from(&source);
        mojito_ast::visit::walk_expr_mut(&mut identities, value);
    }
    construction
}

/// The expression a spelled parameter argument passes, positional or by
/// keyword.
fn spelled_argument_value(argument: &mut mojito_ast::ast::ParamArg) -> &mut Expr {
    match argument {
        mojito_ast::ast::ParamArg::Value(value) => value,
        mojito_ast::ast::ParamArg::Named { value, .. } => spelled_argument_value(value),
    }
}

/// The ordinal of the identity a sugar's spellings past its first derive theirs
/// from, each by its position ([`Checker::derived_construction`]).
const SPELLING_ORDINAL: u32 = u32::MAX - 79;

/// The ordinal of a pack element's construction callee (`Self.Ts`) among
/// the occurrences derived from the initializer list it is spelled for,
/// past the construction's own and its parameter arguments'.
const PACK_ELEMENT_CALLEE_ORDINAL: u32 = u32::MAX - 67;

/// The ordinal of a display's literal marker (`__list_literal__=None`,
/// `__set_literal__=None`, `__dict_literal__=None`) among the occurrences derived from the display,
/// past the construction's own (0) and its synthesized parameter arguments
/// (1...), so every check of the display names the same marker and its
/// `NoneType` conversion. A display carries one marker.
const LITERAL_MARKER_ORDINAL: u32 = u32::MAX - 65;

/// The ordinal of a dictionary display's synthesized key list display
/// (`[k…]`, its literal constructor's first argument) among the
/// occurrences derived from the display.
const DICT_KEYS_ORDINAL: u32 = u32::MAX - 73;

/// The ordinal of a dictionary display's synthesized value list display
/// (`[v…]`, its literal constructor's second argument) among the
/// occurrences derived from the display.
const DICT_VALUES_ORDINAL: u32 = u32::MAX - 74;

/// `expression` (a static call, a member read, or an applied member) over
/// the receiver `receiver` gives for its own: the same read, spelled under
/// `expression`'s identity. `None` when `expression` has no receiver or
/// `receiver` replaces none.
fn over_receiver(expression: &Expr, receiver: impl Fn(&Expr) -> Option<Box<Expr>>) -> Option<Expr> {
    let spelled = match &expression.kind {
        ExprKind::MethodCall {
            object,
            method,
            args,
            kwargs,
        } => ExprKind::MethodCall {
            object: receiver(object)?,
            method: method.clone(),
            args: args.clone(),
            kwargs: kwargs.clone(),
        },
        ExprKind::Member { object, field } => ExprKind::Member {
            object: receiver(object)?,
            field: field.clone(),
        },
        ExprKind::Invoke {
            callee,
            param_args,
            args,
            kwargs,
        } => {
            let ExprKind::Member { object, field } = &callee.kind else {
                return None;
            };
            ExprKind::Invoke {
                callee: Box::new(spelled_node(
                    expression,
                    1,
                    ExprKind::Member {
                        object: receiver(object)?,
                        field: field.clone(),
                    },
                    callee.span,
                )),
                param_args: param_args.clone(),
                args: args.clone(),
                kwargs: kwargs.clone(),
            }
        }
        _ => return None,
    };
    Some(spelled_node(expression, 0, spelled, expression.span))
}

/// The receiver of `expression`, a static call, a member read, or an
/// applied member. `None` for any other expression.
fn receiver_of(expression: &Expr) -> Option<&Expr> {
    match &expression.kind {
        ExprKind::MethodCall { object, .. } | ExprKind::Member { object, .. } => Some(object),
        ExprKind::Invoke { callee, .. } => match &callee.kind {
            ExprKind::Member { object, .. } => Some(object),
            _ => None,
        },
        _ => None,
    }
}

/// The type spelling `value` read as `expression`'s receiver, in its source
/// under identities derived from its own: ordinal 0 is the spelled
/// expression, 1 an applied member's callee.
fn derived_receiver(expression: &Expr, value: &Expr) -> Box<Expr> {
    let mut receiver = value.clone();
    receiver.source.clone_from(&expression.source);
    mojito_ast::visit::walk_expr_mut(
        &mut mojito_ast::visit::DerivedIdentities {
            parent: expression.syntax_id,
            next: 2,
        },
        &mut receiver,
    );
    Box::new(receiver)
}

/// The callee and bracket arguments of a type alias's parameter
/// expression that applies a name (`Scalar[DType.float64]`, `Sized[n]`) or
/// is one (`Float64`). `None` for any other spelling.
fn alias_application(value: &Expr) -> Option<(String, Vec<mojito_ast::ast::ParamArg>)> {
    match &value.kind {
        ExprKind::Identifier(name) => Some((name.clone(), Vec::new())),
        _ => value
            .bracket_application()
            .map(|(name, args)| (name.to_string(), args.into_owned())),
    }
}

/// The member application an invocation's callee and bracket list spell
/// (`ParameterList.of[4, 5]` of `ParameterList.of[4, 5]()`), as a
/// compile-time expression. `None` when a bracket argument is a keyword
/// whose value is itself named.
fn member_application(callee: &Expr, param_args: &[mojito_ast::ast::ParamArg]) -> Option<Expr> {
    use mojito_ast::ast::{ParamArg, SubscriptArg};
    let value = |argument: &ParamArg| match argument {
        ParamArg::Value(value) => Some(value.clone()),
        ParamArg::Named { .. } => None,
    };
    let args = param_args
        .iter()
        .map(|argument| match argument {
            ParamArg::Named { name, value: named } => Some(SubscriptArg::Keyword {
                name: name.clone(),
                value: value(named)?,
            }),
            positional @ ParamArg::Value(_) => value(positional).map(SubscriptArg::Index),
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Expr::new(
        ExprKind::MultiIndex {
            object: Box::new(callee.clone()),
            args,
        },
        callee.span,
    ))
}

/// Whether `expression` is a call of `type_of`.
fn is_type_of(expression: &Expr) -> bool {
    matches!(&expression.kind, ExprKind::Call { name, .. } if name == "type_of")
}

/// The member spelling `spelled` with each `Self` read as the type
/// `receiver` spells (`Box[Self.n + 1]` through `T[t]` is `Box[T[t].n +
/// 1]`). `None` when `receiver` spells no type, or `Self` stays in a
/// position no substitution reaches.
fn self_at_receiver(mut spelled: Expr, receiver: &Expr) -> Option<Expr> {
    struct SelfAt<'r> {
        expression: &'r Expr,
    }
    impl mojito_ast::visit::MutVisitor for SelfAt<'_> {
        fn visit_expr_mut(&mut self, expr: &mut Expr) {
            if matches!(&expr.kind, ExprKind::Identifier(name) if name == "Self") {
                expr.kind = self.expression.kind.clone();
            }
        }
    }
    mojito_ast::visit::walk_expr_mut(
        &mut SelfAt {
            expression: receiver,
        },
        &mut spelled,
    );
    (!reads_self(&spelled)).then_some(spelled)
}

/// The name chain `spelling` rebuilt at the use site `span`: a name, its
/// application (`Pair[Int]`), or a member of such a chain (`Self.T`,
/// `TypeList.of`), each node with a fresh syntax id so that no checked
/// record keyed by the member body's own nodes is shared. `None` for any
/// other spelling.
fn type_spelling_at(spelling: &Expr, span: mojito_common::token::Span) -> Option<Expr> {
    match &spelling.kind {
        ExprKind::Identifier(name) => Some(Expr::new(ExprKind::Identifier(name.clone()), span)),
        _ if let Some((name, args)) = spelling.bracket_application() => {
            (name != "__mlir_attr").then(|| mojito_ast::ast::named_subscript(name, &args, span))?
        }
        ExprKind::Member { object, field } => Some(Expr::new(
            ExprKind::Member {
                object: Box::new(type_spelling_at(object, span)?),
                field: field.clone(),
            },
            span,
        )),
        _ => None,
    }
}

/// Whether `expr` spells `Self` or a read of a `Self` parameter.
fn reads_self(expr: &Expr) -> bool {
    struct ReadsSelf(bool);
    impl mojito_ast::visit::Visitor for ReadsSelf {
        fn visit_expr(&mut self, expr: &Expr) {
            if matches!(&expr.kind, ExprKind::Identifier(name) | ExprKind::Call { name, .. }
                if name == "Self")
            {
                self.0 = true;
            }
        }
    }
    let mut reads = ReadsSelf(false);
    mojito_ast::visit::walk_expr(&mut reads, expr);
    reads.0
}

#[cfg(test)]
mod type_spelling_tests {
    use super::super::expr_builders::{call, ident, index, int, member, multi_index};
    use super::type_spelling_at;
    use mojito_common::token::DUMMY_SPAN;

    #[test]
    fn a_name_chain_is_rebuilt_at_the_use_site() {
        for spelling in [
            ident("Self"),
            ident("Int"),
            member(ident("Self"), "T"),
            member(ident("TypeList"), "of"),
            index(ident("Pair"), ident("Int")),
        ] {
            assert_eq!(
                type_spelling_at(&spelling, DUMMY_SPAN),
                Some(spelling.clone())
            );
        }
    }

    #[test]
    fn any_other_spelling_has_no_rebuild() {
        for spelling in [
            index(member(ident("Self"), "Get"), int(0)),
            multi_index(member(ident("M"), "A"), vec![int(1), int(2)]),
            member(call("type_of", vec![ident("x")]), "T"),
            member(call("f", vec![]), "H"),
            index(ident("__mlir_attr"), ident("x")),
        ] {
            assert_eq!(
                type_spelling_at(&spelling, DUMMY_SPAN),
                None,
                "{spelling:?}"
            );
        }
    }
}

#[cfg(test)]
mod construction_tests {
    use super::super::expr_builders::int;
    use super::*;

    fn sugar() -> Expr {
        Expr::new(
            ExprKind::ListLit(vec![int(1)]),
            mojito_common::token::DUMMY_SPAN,
        )
    }

    fn construction_of(name: &str) -> ExprKind {
        ExprKind::Call {
            name: name.to_string(),
            param_args: Vec::new(),
            args: vec![int(1)],
            kwargs: Vec::new(),
        }
    }

    #[test]
    fn each_distinct_construction_of_a_sugar_has_a_node_of_its_own() {
        let mut ctx = Context::new();
        let checker = Checker::new(&mut ctx);
        let sugar = sugar();
        let node = |name| {
            let construction = checker.derived_construction(&sugar, construction_of(name));
            checker.make_construction(&sugar, &construction).unwrap();
            assert_eq!(checker.spelled_construction(&sugar), Some(construction));
            checker.value_use(&sugar.source_span()).construction
        };
        let (list, array) = (node("List"), node("Array"));
        assert!(list.is_some() && array.is_some());
        assert_ne!(list, array);
        assert_eq!(node("List"), list);
    }

    #[test]
    fn a_probe_keeps_the_identity_of_each_construction_made_in_it() {
        let mut ctx = Context::new();
        let checker = Checker::new(&mut ctx);
        let sugar = sugar();
        let spelled = |name| {
            checker
                .derived_construction(&sugar, construction_of(name))
                .source_span()
        };
        let (list, array) = checker.query(|| (spelled("List"), spelled("Array")));
        assert_ne!(list, array);
        assert_eq!(spelled("Array"), array);
        assert_eq!(spelled("List"), list);
    }

    #[test]
    fn constructions_of_two_instances_are_distinct() {
        let mut ctx = Context::new();
        let checker = Checker::new(&mut ctx);
        let sugar = sugar();
        let of = |instance| {
            checker
                .distinct_construction(&sugar, construction_of("It"), instance)
                .source_span()
        };
        let int = Some(AstType::int(checker.ctx));
        let (bound, unbound) = (of(int), of(None));
        assert_ne!(bound, unbound);
        let instances = checker.spelled_instances.borrow();
        assert!(instances.contains_key(&bound) && !instances.contains_key(&unbound));
    }
}
