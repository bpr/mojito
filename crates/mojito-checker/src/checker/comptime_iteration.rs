//! A `comptime for` over any iterable: upstream's iterator protocol. The iterable is spelled as its
//! `__iter__()` call, as upstream's `parseParamFor` emits it, and the loop
//! steps that iterator through the bundled `std.builtin._stubs` functions,
//! named by module path as upstream's `getBuiltinFunction` names them.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;
use mojito_dialect::kgen::types::StructType as LiteralStructType;
use mojito_dialect::lit::origin::{place_owner, root_and_path, static_at, uncast};
use mojito_dialect::mojito::VariadicPackType;
use mojito_dialect::types::PayloadTyArg;

impl Checker<'_> {
    /// Check a `comptime for` over `iter` by upstream's iterator protocol:
    /// the loop's binder is the iterator `iter.__iter__()` starts, and the
    /// variable is an alias of `paramfor_next_value` over it, which each
    /// body copy materializes. The body is checked once, as any `comptime
    /// for` body is. `source` is the iterable as written, which the spelled
    /// call stands in for and the loop header's record keys on.
    pub(super) fn check_comptime_iterator_for(
        &mut self,
        stmt: &Stmt,
        var: &str,
        (source, iter): (&Expr, &Expr),
        body: &[Stmt],
        ret: Option<&Ty>,
    ) -> Result<(), TypeError> {
        let (call, iterator_ty, element_ty) = {
            let _position = self.comptime_position();
            self.comptime_iterator_protocol(source, iter)?
        };
        let binder = comptime_iterator_binder(source, &iterator_ty);
        let reference = binder.as_decl_ref().cloned().ok_or_else(|| {
            TypeError::InvariantViolation("a comptime for iterator binder is no reference".into())
        })?;
        let key = reference.id.owner.to_string();
        let iterator_shape = self.param_context.type_shape(iterator_ty.clone());
        let stub = |item: LangItem, meta| {
            self.param_context.apply(
                item.linked(),
                &[iterator_shape.clone(), binder.clone()],
                meta,
            )
        };
        let has_next = stub(
            LangItem::ParamforHasNext,
            mojito_types::param_expr::MetaTy::value(Ty::bool()),
        );
        let next_iter = stub(
            LangItem::ParamforNextIter,
            mojito_types::param_expr::MetaTy::value(iterator_ty.clone()),
        );
        let element = stub(
            LangItem::ParamforNextValue,
            mojito_types::param_expr::MetaTy::value(element_ty.clone()),
        );
        let initial = self
            .named_application(iter, &names_read(iter), iterator_ty.clone())
            .ok_or_else(|| {
                TypeError::InvariantViolation("a comptime for iterator names no function".into())
            })?;
        self.record_spelled_construction(source, call, self.type_handle(&iterator_ty)?)?;
        self.record_at(source.source_span()).comptime_iteration =
            Some(Box::new(mojito_checked::checked::ComptimeIteration {
                binder: reference.clone(),
                initial,
                has_next,
                next_iter,
                next_value: element.clone(),
            }));
        let before = self.uninitialized.borrow().clone();
        self.push_scope();
        if let Some(bindings) = self.compile_time_bindings.last_mut() {
            bindings.insert(var.to_string());
        }
        let level = self.param_depth().saturating_sub(1);
        if let Some(scope) = self.local_comptime_parameters.last_mut() {
            scope.insert(var.to_string(), (level, element));
        }
        // The iterator is a binder in scope, which a function lifted in the
        // body over the variable takes; no spelling names it.
        self.edit_innermost_value_scope(|scope| {
            scope.insert(key.clone(), binder);
        });
        let index = mojito_types::types::ParamDecl::Value {
            id: reference.id.clone(),
            name: reference.name.to_string(),
            ty: iterator_ty,
            default: None,
            callable_default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        };
        let result = self
            .declare_immutable(var, self.type_handle(&element_ty)?)
            .and_then(|()| {
                self.record_statement_binding(stmt, var);
                self.in_comptime_loop(index, |checker| checker.check_block(body, ret, true))
            });
        self.edit_innermost_value_scope(|scope| {
            scope.remove(&key);
        });
        self.pop_scope();
        *self.uninitialized.borrow_mut() = before;
        result
    }

    /// Type upstream's desugaring of a `comptime for` over `iter`: the
    /// spelled call `iter.__iter__()`, the iterator type it gives, and the
    /// element type `paramfor_next_value` over that iterator gives, typed
    /// once per iterator type. Each stub is applied to a value of the
    /// iterator type, as upstream's `parseParamFor` passes it the iterator
    /// the `__iter__()` call produced, so the spelled call is not typed
    /// again per stub. The stub calls are typed in a probe, so a
    /// bound the iterator fails (an iterator that is not `Copyable`) is the
    /// call's own rejection and no fact of theirs survives.
    fn comptime_iterator_protocol(
        &self,
        source: &Expr,
        iter: &Expr,
    ) -> Result<(Expr, Ty, Ty), TypeError> {
        let ty = self.infer(iter)?;
        let iterable = ty;
        // A homogeneous variadic is upstream's `VariadicList`, which
        // iterates; read at run time, it is dynamic.
        let has_iter = iterable.isa::<VariadicPackType>(self.ctx)
            || iterable
                .non_pointer_struct(self.ctx)
                .and_then(|applied| self.structs.get(&applied.symbol))
                .is_some_and(|info| info.methods.contains_key("__iter__"));
        if !has_iter {
            return Err(TypeError::Unsupported(format!(
                "'{}' does not implement the '__iter__' method",
                self.iterable_spelling(iterable)
            )));
        }
        if !self.reads_compile_time_alone(iter) {
            return Err(self.dynamic_value_error(iter, "'for' iterator expression"));
        }
        // The receiver is the iterable under identities derived from the
        // call's, so the iterable's own occurrence can stand for the call.
        let mut object = iter.clone();
        mojito_ast::visit::walk_expr_mut(
            &mut mojito_ast::visit::DerivedIdentities {
                parent: mojito_common::token::SyntaxId::derived(
                    source.syntax_id,
                    ITERATOR_CALL_ORDINAL,
                ),
                next: 1,
            },
            &mut object,
        );
        let call = initializer_list::spelled_node(
            source,
            ITERATOR_CALL_ORDINAL,
            ExprKind::MethodCall {
                object: Box::new(object),
                method: "__iter__".to_string(),
                args: Vec::new(),
                kwargs: Vec::new(),
            },
            source.span,
        );
        // The iterator borrows the compile-time value, whose storage is
        // static: no binding of the body it is checked in holds it.
        let storage = static_at(self.ctx, false).origin;
        let iterator = super::origins::map_type_origins(self.ctx, self.infer(&call)?, &|origin| {
            let (root, _) = root_and_path(self.ctx, uncast(self.ctx, origin));
            place_owner(self.ctx, root).map(|_| storage)
        });
        let iterator_ty = self.held_type(iterator)?;
        let known = self
            .comptime_iterator_elements
            .borrow()
            .get(&iterator.0)
            .copied();
        if let Some(element) = known {
            return Ok((call, iterator_ty, self.held_type(element)?));
        }
        let entry = LangItem::ParamforNextValue;
        if !self.binds(entry.linked()) {
            return Err(TypeError::Unsupported(format!(
                "a 'comptime for' over '{}' needs the bundled '{}' module",
                ty.display(self.printer()),
                entry.module()
            )));
        }
        let element_ty = self
            .probe(|| {
                let iterator = self.synthetic_store_value(source, iterator);
                [
                    LangItem::ParamforHasNext,
                    LangItem::ParamforNextIter,
                    LangItem::ParamforNextValue,
                ]
                .iter()
                .enumerate()
                .map(|(ordinal, item)| {
                    let stub = initializer_list::spelled_node(
                        source,
                        u32::try_from(ordinal).unwrap_or(u32::MAX).saturating_add(1),
                        ExprKind::Call {
                            name: item.linked().to_string(),
                            param_args: Vec::new(),
                            args: vec![iterator.clone()],
                            kwargs: Vec::new(),
                        },
                        source.span,
                    );
                    self.infer(&stub)
                })
                .collect::<Result<Vec<_>, _>>()
            })?
            .pop()
            .ok_or_else(|| TypeError::InvariantViolation("no paramfor stub was typed".into()))?;
        self.comptime_iterator_elements
            .borrow_mut()
            .insert(iterator.0, element_ty);
        Ok((call, iterator_ty, self.held_type(element_ty)?))
    }

    /// The iterable a not-iterable rejection names: a compile-time tuple
    /// spells its element types as the elaborator does for the same program,
    /// any other type its own spelling.
    fn iterable_spelling(&self, ty: AstType) -> String {
        let ctx = self.ctx;
        let elements = ty
            .dyn_cast::<LiteralStructType>(ctx)
            .map(|storage| storage.0.iter().copied().map(AstType).collect())
            .or_else(|| ty.runtime_pack_elements(ctx))
            .or_else(|| {
                let applied = ty
                    .non_pointer_struct(ctx)
                    .filter(|applied| applied.symbol == LangItem::Tuple.linked())?;
                Some(
                    applied
                        .args
                        .iter()
                        .filter_map(|argument| match argument {
                            PayloadTyArg::Ty(element) => Some(AstType(*element)),
                            PayloadTyArg::Val(_) | PayloadTyArg::Origin { .. } => None,
                        })
                        .collect::<Vec<_>>(),
                )
            });
        let Some(elements) = elements else {
            return ty.display(self.printer()).to_string();
        };
        let elements: Vec<String> = elements
            .into_iter()
            .map(|element| self.materialized_element_spelling(element))
            .collect();
        format!("{}[{}]", LangItem::Tuple.name(), elements.join(", "))
    }

    /// The element spelling of a materialized compile-time tuple: a literal
    /// element is named by the type it materializes to.
    fn materialized_element_spelling(&self, element: AstType) -> String {
        let ctx = self.ctx;
        let materialized = if element.is_int_literal(ctx) {
            LangItem::Int
        } else if element.is_float_literal(ctx) {
            LangItem::Float64
        } else if element.is_string_literal(ctx) {
            LangItem::String
        } else {
            return element.unqualified_name(self.printer());
        };
        materialized.name().to_string()
    }
}

/// The compile-time binder of a `comptime for` iterator of type `iterator`,
/// upstream's mangled `iter` parameter: the loop's iterable names it, as it
/// names an element binder.
/// The ordinal of a `comptime for`'s `__iter__()` call among the
/// occurrences derived from its iterable, past every ordinal a
/// construction spelled for the iterable derives (an alias application's
/// is 0), so the call and the iterable's own construction are distinct
/// occurrences with distinct facts.
const ITERATOR_CALL_ORDINAL: u32 = u32::MAX - 66;

fn comptime_iterator_binder(iter: &Expr, iterator: &Ty) -> ParamExpr {
    value_binder_expr(
        ParamId::new(&comptime_validation::comptime_for_owner(iter), 0),
        "$iter",
        MetaTy::value(iterator.clone()),
    )
}
