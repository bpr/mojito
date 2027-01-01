//! Typing and capability rules for compiler-known builtin types and operations.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;
use mojito_dialect::kgen::types::SimdDtypeSlot;
use mojito_dialect::types::PayloadDtype;

/// Whether a call's linked callee is the library's `len`.
pub(super) fn names_len(callee: &str) -> bool {
    callee == LangItem::Len.linked()
}

/// Whether a call's linked callee is the library's `range`.
pub(super) fn names_range(callee: &str) -> bool {
    callee == LangItem::Range.linked()
}

/// The common type of two numeric operands, coercing literals as needed, or
/// `None` if they can't be unified (e.g. two different concrete types).
pub(super) fn common_numeric(ctx: &Context, a: AstType, b: AstType) -> Option<AstType> {
    if !a.is_numeric(ctx) || !b.is_numeric(ctx) {
        None
    } else if !a.is_equal_canon(ctx, b) && a.coerces(ctx, b) {
        Some(b)
    } else {
        b.coerces(ctx, a).then_some(a)
    }
}

/// Typing rules for compiler-known builtin types and operations, and the
/// dtype-inferred scalar `range` family.
impl Checker<'_> {
    /// Enforce that a builtin-driven dunder (`__len__`/`__str__`/`__contains__`)
    /// returns its Mojo-mandated type, so `len`/`String`/`in` on a user struct
    /// stay well-typed.
    pub(super) fn require_dunder_ret(
        &self,
        ret: AstType,
        expected: AstType,
        name: &str,
    ) -> Result<AstType, TypeError> {
        if ret.is_equal_canon(self.ctx, expected) {
            Ok(ret)
        } else {
            Err(TypeError::TypeMismatch {
                expected: expected.display(self.printer()).to_string(),
                found: ret.display(self.printer()).to_string(),
                context: format!("return type of '{name}'"),
            })
        }
    }

    /// Whether `ty` is an opaque type parameter, or a conditional type whose
    /// condition is still open, conforming to the named trait `bound`, by a
    /// bound that is or refines it, an assumed conformance, or both arms'.
    /// The numeric-operation traits (`Absable`/`Roundable`/
    /// `Intable`/`Floatable`/`Boolable`/`DivModable`) gate a corresponding
    /// built-in or operator on an opaque `T` this way: the concrete type's
    /// implementation runs after type erasure.
    pub(super) fn param_has_bound(&self, ty: AstType, bound: &str) -> bool {
        (ty.is_type_parameter(self.ctx) || ty.is_conditional(self.ctx))
            && self.conforms_to(ty, bound)
    }

    /// Whether the type parameter `ty` is `Equatable` by its bounds or an
    /// assumed conformance, so `==` and `!=` call its requirements.
    fn equatable_bound(&self, ty: AstType) -> bool {
        ty.is_type_parameter(self.ctx) && self.conforms_to(ty, LangItem::Equatable.linked())
    }

    /// Whether list elements of type `ty` can be compared for equality
    /// (needed by `List.remove`/`count`/`index`) — the same scalar set
    /// `==`/`!=` accept.
    pub(super) fn is_list_equatable(&self, ty: AstType) -> bool {
        ty.is_numeric(self.ctx)
            || ty.is_bool(self.ctx)
            || ty.is_string_literal(self.ctx)
            || ty.is_dtype(self.ctx)
            || self.equatable_bound(ty)
    }

    /// Whether a value of `ty` supports equality, a tuple's storage where
    /// each element does. It recurses so nested tuple comparisons and
    /// membership stay structural without making `List` equality part of this
    /// compiler-known subset.
    pub(super) fn is_storage_equatable(&self, ty: AstType) -> bool {
        ty.storage_elements(self.ctx).map_or_else(
            || self.is_list_equatable(ty),
            |elements| elements.into_iter().all(|ty| self.is_storage_equatable(ty)),
        )
    }

    /// Require a built-in call to have exactly `n` arguments, and return the
    /// inferred type of each.
    pub(super) fn builtin_args(
        &self,
        name: &str,
        n: usize,
        args: &[Expr],
    ) -> Result<Vec<AstType>, TypeError> {
        if args.len() != n {
            return Err(TypeError::ArityMismatch {
                name: name.to_string(),
                expected: n,
                got: args.len(),
            });
        }
        // A builtin reads an argument's capabilities off its bounds, which an
        // element of an unbound pack has through its view.
        args.iter()
            .map(|a| {
                let ty = self.infer(a)?;
                self.borrow_reference_result_argument(a);
                Ok(self.capable_type(ty))
            })
            .collect()
    }

    /// A builtin reads its arguments; one that is a reference result
    /// (`len(v[List[Int]])` on the self-hosted `Variant`'s projection) is
    /// read through the retained handle, not copied out.
    pub(super) fn borrow_reference_result_argument(&self, argument: &Expr) {
        if self.infer_reference_value(argument).is_some() {
            self.record_at(argument.source_span())
                .borrowed_read_call_place = true;
            self.settle_passing(&argument.source_span());
        }
    }

    /// A read-only operand (an operator's, a condition's) over a named
    /// nominal place reads it in place, as a `read` parameter would, rather
    /// than taking the lifecycle copy: it never copies an `Error`,
    /// upstream's library struct.
    pub(super) fn borrow_nominal_place_argument(&self, argument: &Expr, ty: AstType) {
        let nominal = ty
            .non_pointer_struct(self.ctx)
            .is_some_and(|applied| self.structs.contains_key(applied.symbol.as_str()));
        if matches!(argument.kind, ExprKind::Identifier(_)) && nominal {
            self.record_at(argument.source_span())
                .borrowed_read_call_place = true;
            self.settle_passing(&argument.source_span());
        }
    }

    /// A read dunder reached through a bound reads a named operand of a
    /// parameter type or a pack element (`Ts[i]`) where it lies, as
    /// [`Self::borrow_nominal_place_argument`] reads a struct operand: the
    /// instance's dunder takes it by `read`. An element an accessor returns
    /// by reference (`bag.storage[i]`) is read through that reference
    /// likewise.
    pub(super) fn borrow_parameter_place_argument(&self, argument: &Expr, ty: AstType) {
        let named = matches!(argument.kind, ExprKind::Identifier(_));
        let element = matches!(argument.kind, ExprKind::Index { .. })
            && self.infer_reference_value(argument).is_some();
        let open = ty.is_type_parameter(self.ctx) || ty.expression(self.ctx).is_some();
        if (named || element) && open {
            self.record_at(argument.source_span())
                .borrowed_read_call_place = true;
            self.settle_passing(&argument.source_span());
        }
    }

    /// Scalar `range` inference for the dtype-inferred family. Upstream's
    /// `range[dtype: DType, //](...)` overloads are infer-only — there is no
    /// explicit-argument spelling — so the linked Int overload set cannot
    /// host them as source defs. Called only after ordinary overload
    /// selection found no match; returns `None` when no argument names a
    /// concrete non-Int scalar, so the ordinary no-match error stands. On
    /// success the call is spelled as the construction of the linked range
    /// struct at the dtype (`NodeFacts::spelled_construction`), typed
    /// as any construction is, and the checked arena hands the emitter that
    /// construction in the call's place.
    pub(super) fn infer_scalar_range(
        &self,
        span: &mojito_common::token::SourceSpan,
        args: &[Expr],
    ) -> Result<Option<AstType>, TypeError> {
        if args.is_empty() || args.len() > 3 {
            return Ok(None);
        }
        let mut tys = Vec::with_capacity(args.len());
        for arg in args {
            tys.push(self.infer(arg)?);
        }
        let mut dtype: Option<Dtype> = None;
        let mut triggered = false;
        for ty in &tys {
            let this = match ty.scalar_simd_dtype(self.ctx) {
                Some(dtype) => {
                    triggered |= !matches!(dtype, Dtype::Int | Dtype::UInt);
                    Some(dtype)
                }
                None if ty.is_numeric_literal(self.ctx) => None,
                // Not a scalar-range shape at all (a symbolic lane included);
                // the ordinary no-matching-overload diagnostic stands.
                None => return Ok(None),
            };
            if let (Some(current), Some(this)) = (&dtype, this)
                && *current != this
            {
                return Err(TypeError::TypeMismatch {
                    expected: format!(
                        "{}[{}.{}]",
                        LangItem::Scalar.name(),
                        LangItem::DType.name(),
                        current.name()
                    ),
                    found: ty.display(self.printer()).to_string(),
                    context: "range arguments must share one dtype".to_string(),
                });
            }
            dtype = dtype.or(this);
        }
        if !triggered {
            return Ok(None);
        }
        let dtype = dtype.expect("a triggering argument carries a concrete dtype");
        if dtype == Dtype::Bool {
            return Err(TypeError::Unsupported(
                "range requires a numeric dtype".to_string(),
            ));
        }
        if dtype.is_float() && args.len() != 3 {
            return Err(TypeError::Unsupported(
                "a floating-point range requires an explicit step; use range(start, end, step)"
                    .to_string(),
            ));
        }
        for ty in &tys {
            if !ty.splats_to(self.ctx, &SimdDtypeSlot::Known(PayloadDtype(dtype))) {
                return Err(TypeError::TypeMismatch {
                    expected: AstType::scalar(self.ctx, dtype)
                        .display(self.printer())
                        .to_string(),
                    found: ty.display(self.printer()).to_string(),
                    context: "range argument".to_string(),
                });
            }
        }
        let family = if dtype.is_float() {
            LangItem::FloatStridedRange.name()
        } else {
            mojito_dialect::library_names::SCALAR_RANGE_FAMILY[args.len() - 1].name()
        };
        // The pin's overloads return the family struct at the inferred
        // dtype: the call is spelled as that struct's construction, under
        // the linked (module-qualified) name the checker registered.
        let linked = self
            .structs
            .keys()
            .filter(|name| *name == family || name.ends_with(&format!("${family}")))
            .min()
            .map(str::to_string)
            .ok_or_else(|| {
                TypeError::InvariantViolation(format!(
                    "scalar range family '{family}' is not linked"
                ))
            })?;
        let syntax = span.syntax.ok_or_else(|| {
            TypeError::InvariantViolation("scalar range call has no syntax identity".to_string())
        })?;
        let sugar = Expr {
            kind: ExprKind::Call {
                name: "range".to_string(),
                param_args: Vec::new(),
                args: args.to_vec(),
                kwargs: Vec::new(),
            },
            span: span.span,
            source: span.source.clone(),
            syntax_id: syntax,
        };
        let dtype_argument = Expr::new(
            ExprKind::Member {
                object: Box::new(Expr::new(
                    ExprKind::Identifier(LangItem::DType.linked().to_string()),
                    span.span,
                )),
                field: dtype.name().to_string(),
            },
            span.span,
        );
        let construction = super::initializer_list::derived_construction(
            &sugar,
            ExprKind::Call {
                name: linked,
                param_args: vec![mojito_ast::ast::ParamArg::Value(dtype_argument)],
                args: args.to_vec(),
                kwargs: Vec::new(),
            },
        );
        let ty = self.infer(&construction)?;
        self.record_spelled_construction(&sugar, construction, ty)?;
        Ok(Some(ty))
    }
}
