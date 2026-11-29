//! Typing and capability rules for compiler-known builtin types and operations.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;
use mojito_types::types::TyKind;
pub use mojito_types::types::{builtin_copy_is_value_read, callable_environment_coerces, coerces};

pub(super) use mojito_types::conformance::{is_numeric, is_scalar, simd_valued_ty};
pub(super) use mojito_types::types::default_literal;

/// The failed `comptime assert` of upstream's `@implicit
/// SIMD.__init__(FloatLiteral)` at the integer `target` a float literal
/// constructs (`Int(3.9)`, `Int8(3.9)`, `SIMD[DType.int, 4](3.9)`).
pub(super) fn float_literal_conversion_error(target: &impl std::fmt::Display) -> TypeError {
    TypeError::BadCall {
        func: target.to_string(),
        reason: format!(
            "constraint failed: {}",
            mojito_types::types::FLOAT_LITERAL_CONVERSION_MESSAGE
        ),
    }
}

/// Whether a call's linked callee is `len`: the library's lang item, or the
/// checker's own builtin of a program linked without the prelude.
pub(super) fn names_len(callee: &str) -> bool {
    callee == LangItem::Len.linked() || callee == "len"
}

/// Whether a call's linked callee is `range`: the library's lang item, or
/// the checker's own builtin of a program linked without the prelude.
pub(super) fn names_range(callee: &str) -> bool {
    callee == LangItem::Range.linked() || callee == "range"
}

/// Enforce that a builtin-driven dunder (`__len__`/`__str__`/`__contains__`)
/// returns its Mojo-mandated type, so `len`/`String`/`in` on a user struct stay
/// well-typed.
pub(super) fn require_dunder_ret(ret: Ty, expected: &Ty, name: &str) -> Result<Ty, TypeError> {
    if ret == *expected {
        Ok(ret)
    } else {
        Err(TypeError::TypeMismatch {
            expected: expected.to_string(),
            found: ret.to_string(),
            context: format!("return type of '{name}'"),
        })
    }
}

/// The common type of two numeric operands, coercing literals as needed, or
/// `None` if they can't be unified (e.g. two different concrete types).
pub(super) fn common_numeric(a: &Ty, b: &Ty) -> Option<Ty> {
    if !is_numeric(a) || !is_numeric(b) {
        return None;
    }
    if a == b {
        Some(a.clone())
    } else if coerces(a, b) {
        Some(b.clone())
    } else if coerces(b, a) {
        Some(a.clone())
    } else {
        None
    }
}

/// Type inference for compiler-known builtin free functions
/// (`print`, `len`, `range`, conversions, …). Moved from `checker.rs`.
impl Checker {
    /// Whether `ty` is an opaque type parameter, or a conditional type whose
    /// condition is still open, conforming to the named trait `bound`, by a
    /// bound that is or refines it, an assumed conformance, or both arms'.
    /// The numeric-operation traits (`Absable`/`Roundable`/
    /// `Intable`/`Floatable`/`Boolable`/`DivModable`) gate a corresponding
    /// built-in or operator on an opaque `T` this way: the concrete type's
    /// implementation runs after type erasure.
    pub(super) fn param_has_bound(&self, ty: &Ty, bound: &str) -> bool {
        (matches!(ty.kind(), TyKind::Param { .. }) || ty.kind().is_conditional())
            && self.conforms_to(ty, bound)
    }

    /// Whether the type parameter `ty` is `Equatable` by its bounds or an
    /// assumed conformance, so `==` and `!=` call its requirements.
    pub(super) fn equatable_bound(&self, ty: &Ty) -> bool {
        matches!(ty.kind(), TyKind::Param { .. })
            && self.conforms_to(ty, LangItem::Equatable.linked())
    }

    /// Whether list elements of type `ty` can be compared for equality
    /// (needed by `List.remove`/`count`/`index`) — the same scalar set
    /// `==`/`!=` accept.
    pub(super) fn is_list_equatable(&self, ty: &Ty) -> bool {
        is_numeric(ty)
            || ty.is_bool()
            || ty.is_string_literal()
            || mojito_types::types::is_dtype(ty)
            || self.equatable_bound(ty)
    }

    /// Whether every element in a tuple supports equality. Tuples recurse so
    /// nested tuple comparisons and membership stay structural without making
    /// `List` equality part of this compiler-known subset.
    pub(super) fn tuple_elements_equatable(&self, elements: &[Ty]) -> bool {
        elements.iter().all(|ty| match ty.kind() {
            TyKind::Tuple(nested) => self.tuple_elements_equatable(nested),
            _ => self.is_list_equatable(ty),
        })
    }

    /// Type the built-in `input(prompt)`: the prompt is a compile-time or
    /// nominal `String`, the line read from standard input materializes as
    /// the nominal `String`, and the call raises `Error` at end of input.
    pub(super) fn infer_input(&self, span: SourceSpan, args: &[Expr]) -> Result<Ty, TypeError> {
        let tys = self.builtin_args("input", 1, args)?;
        self.bind_read_builtin_argument(&span, &args[0], &tys[0]);
        let nominal_prompt = (tys[0])
            .kind()
            .as_non_pointer_struct()
            .is_some_and(|(name, args)| {
                args.is_empty() && mojito_symbol::symbol::is_stdlib_string_struct(name)
            });
        if tys[0].is_string_literal() || nominal_prompt {
            self.record_call_effect(span, Ty::error());
            self.require_error("call to raising function 'input'", Ty::error())?;
            self.builtin_string_result("input")
        } else {
            Err(TypeError::TypeMismatch {
                expected: LangItem::String.name().to_string(),
                found: tys[0].to_string(),
                context: "argument to 'input'".to_string(),
            })
        }
    }

    /// Require a built-in call to have exactly `n` arguments, and return the
    /// inferred type of each.
    pub(super) fn builtin_args(
        &self,
        name: &str,
        n: usize,
        args: &[Expr],
    ) -> Result<Vec<Ty>, TypeError> {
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
                Ok(self.opaque_element(&ty).unwrap_or(ty))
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
        }
    }

    /// Bind `argument`, of type `ty`, as the `read` parameter of upstream's
    /// library function a builtin stands for (`input`, `abort`) binds it:
    /// a memory-only operand is passed as the `!lit.ref` of its storage (a
    /// named place or reference result where it lies, an owned temporary
    /// in its call-result slot, which the caller destroys once the call
    /// returns), and a register-passable one by value.
    pub(super) fn bind_read_builtin_argument(&self, site: &SourceSpan, argument: &Expr, ty: &Ty) {
        self.borrow_reference_result_argument(argument);
        self.record_read_temporary_argument(argument);
        self.record_operand_convention(
            site,
            mojito_checked::checked::CheckedCallArgumentSource::Positional(0),
            None,
            self.memory_only(ty),
        );
    }

    /// A read-only builtin (`len`, `print`) over a named nominal place reads
    /// it in place, as a `read` parameter would, rather than taking the
    /// lifecycle copy: `len(xs)` never copies the list (and never reads
    /// slots an `unsafe_uninit_length` construction left unwritten), and
    /// `print(e)` never copies the `Error`, upstream's library struct.
    pub(super) fn borrow_nominal_place_argument(&self, argument: &Expr, ty: &Ty) {
        let nominal = ty
            .kind()
            .as_non_pointer_struct()
            .is_some_and(|(name, _)| self.structs.contains_key(name));
        if matches!(argument.kind, ExprKind::Identifier(_)) && nominal {
            self.record_at(argument.source_span())
                .borrowed_read_call_place = true;
        }
    }

    /// A read dunder reached through a bound reads a named operand of a
    /// parameter type or a pack element (`Ts[i]`) where it lies, as
    /// [`Self::borrow_nominal_place_argument`] reads a struct operand: the
    /// instance's dunder takes it by `read`. An element an accessor returns
    /// by reference (`bag.storage[i]`) is read through that reference
    /// likewise.
    pub(super) fn borrow_parameter_place_argument(&self, argument: &Expr, ty: &Ty) {
        let named = matches!(argument.kind, ExprKind::Identifier(_));
        let element = matches!(argument.kind, ExprKind::Index { .. })
            && self.infer_reference_value(argument).is_some();
        if (named || element) && matches!(ty.kind(), TyKind::Param { .. } | TyKind::Dependent(_)) {
            self.record_at(argument.source_span())
                .borrowed_read_call_place = true;
        }
    }

    /// `len` over a named tuple or pack reads the storage where it lies, as
    /// upstream's `len[T: Sized](value: T)` takes it by `read`: taking the
    /// length copies no element.
    pub(super) fn borrow_storage_place_argument(&self, argument: &Expr, ty: &Ty) {
        if matches!(argument.kind, ExprKind::Identifier(_))
            && matches!(
                ty.kind(),
                TyKind::Tuple(_) | TyKind::RuntimePack(_) | TyKind::VariadicPack(_)
            )
        {
            self.record_at(argument.source_span())
                .borrowed_read_call_place = true;
        }
    }

    /// Type `abs(x)`: a numeric argument, returning the same numeric type.
    /// A call reaches this rule only where no `abs` binding exists — a
    /// module loaded while the prelude bootstraps, or a program linked
    /// without the prelude; elsewhere it calls `std.math.abs`.
    pub(super) fn infer_abs(&self, args: &[Expr]) -> Result<Ty, TypeError> {
        let tys = self.builtin_args("abs", 1, args)?;
        // A numeric value, or an opaque `T: Absable` — `abs` returns the same type
        // (`__abs__(self) -> Self`); the concrete impl runs after type erasure.
        if is_numeric(&tys[0]) || self.param_has_bound(&tys[0], LangItem::Absable.linked()) {
            Ok(tys[0].clone())
        } else if let Some(result) =
            self.struct_operation(&tys[0], LangItem::Absable.linked(), "__abs__", &[])
        {
            // A concrete struct routes through `__abs__(self) -> Self`.
            result
        } else {
            Err(TypeError::TypeMismatch {
                expected: "a numeric value".to_string(),
                found: tys[0].to_string(),
                context: "argument to 'abs'".to_string(),
            })
        }
    }

    /// Type `min(a, b)` / `max(a, b)`: two numeric arguments unified like an
    /// operator (no concrete-type mixing), returning their common type. A
    /// call reaches this rule only where no `max`/`min` binding exists — a
    /// module loaded while the prelude bootstraps, or a program linked
    /// without the prelude; elsewhere it calls `std.math`'s overloads.
    /// Two literals of different values materialize, to `Float64` beside
    /// a float and else `Int`, the result of the `std.math` overload the
    /// rule stands in for.
    pub(super) fn infer_min_max(&self, name: &str, args: &[Expr]) -> Result<Ty, TypeError> {
        let tys = self.builtin_args(name, 2, args)?;
        if tys[0] != tys[1] && tys.iter().all(|ty| ty.kind().is_numeric_literal()) {
            let target = if tys.iter().any(Ty::is_float_literal) {
                Ty::float64()
            } else {
                Ty::int()
            };
            for (arg, ty) in args.iter().zip(&tys) {
                self.record_literal_materializations(arg, ty, &target)?;
            }
            return Ok(target);
        }
        let result = common_numeric(&tys[0], &tys[1]).ok_or_else(|| TypeError::BadOperator {
            op: name.to_string(),
            operands: format!("{} and {}", tys[0], tys[1]),
        })?;
        for (arg, ty) in args.iter().zip(&tys) {
            if ty.kind().is_numeric_literal() && *ty != result {
                self.record_literal_materializations(arg, ty, &result)?;
            }
        }
        Ok(result)
    }

    pub(super) fn len_result_for_type(&self, ty: &Ty) -> Result<Option<Ty>, TypeError> {
        if let TyKind::Dependent(dependent) = ty.kind()
            && let Some((elements, _)) = dependent.selection()
        {
            for element in elements {
                match self.len_result_for_type(element)?.as_ref().map(Ty::kind) {
                    Some(kind) if kind.is_int() => {}
                    _ => return Ok(None),
                }
            }
            return Ok(Some(Ty::int()));
        }
        // `len(c)` on a struct dispatches to `c.__len__()` (`Sized`), which
        // must return `Int`: a vector's or scalar's is `SIMD`'s, and a literal
        // argument materializes to one first.
        if let Some(result) = self.struct_dunder(&default_literal(ty), "__len__", &[]) {
            return result
                .and_then(|ret| require_dunder_ret(ret, &Ty::int(), "__len__"))
                .map(Some);
        }
        // A pack's storage answers `Sized` where it stands.
        if mojito_types::conformance::modelled_declares(
            &default_literal(ty),
            LangItem::Sized.linked(),
            &mut |_, _| true,
        ) {
            return Ok(Some(Ty::int()));
        }
        if let Some((name, _)) = ty.kind().as_non_pointer_struct()
            && !self.structs.contains_key(name)
            && (list_element(ty).is_some()
                || set_element(ty).is_some()
                || dict_elements(ty).is_some()
                || tuple_elements(ty).is_some()
                || mojito_types::types::is_range_type(ty)
                || mojito_types::types::scalar_range_parts(ty).is_some())
        {
            return Ok(Some(Ty::int()));
        }
        // `len(x)` on an opaque type parameter is permitted when it conforms
        // to either of upstream's `len` overload bounds, `Sized` or
        // `SizedRaising` — the concrete type's `__len__` runs after
        // elaboration.
        if matches!(ty.kind(), TyKind::Param { .. })
            && [LangItem::Sized, LangItem::SizedRaising]
                .into_iter()
                .any(|item| self.conforms_to(ty, item.linked()))
        {
            return Ok(Some(Ty::int()));
        }
        Ok(None)
    }

    /// Type `len(x)` for a program linked without the prelude, as a phase
    /// test links, where every possible type of a dependent input must
    /// fulfill the same `Sized`/`__len__ -> Int` contract the library `len`
    /// asks.
    pub(super) fn infer_len(&self, args: &[Expr]) -> Result<Ty, TypeError> {
        let tys = self.builtin_args("len", 1, args)?;
        self.borrow_nominal_place_argument(&args[0], &tys[0]);
        self.borrow_storage_place_argument(&args[0], &tys[0]);
        if let Some(result) = self.len_result_for_type(&tys[0])? {
            return Ok(result);
        }
        Err(TypeError::NoMatchingFunction {
            name: "len".to_string(),
        })
    }

    /// Type the built-in `range(stop)` / `range(start, stop)` /
    /// `range(start, stop, step)`. All arguments must be `Int`; the result is a
    /// `range`. A zero `step` is valid and produces an empty sequence.
    pub(super) fn infer_range(&self, args: &[Expr]) -> Result<Ty, TypeError> {
        if args.is_empty() {
            return Err(TypeError::ArityMismatch {
                name: "range".to_string(),
                expected: 1,
                got: 0,
            });
        }
        if args.len() > 3 {
            return Err(TypeError::ArityMismatch {
                name: "range".to_string(),
                expected: 3,
                got: args.len(),
            });
        }
        for (i, arg) in args.iter().enumerate() {
            let arg_ty = self.infer(arg)?;
            if !self.coerces_by_origins(&arg_ty, &Ty::int()) {
                return Err(TypeError::TypeMismatch {
                    expected: ScalarKind::Int.name().to_string(),
                    found: arg_ty.to_string(),
                    context: format!("argument {} to 'range'", i + 1),
                });
            }
            self.record_literal_materializations(arg, &arg_ty, &Ty::int())?;
        }
        Ok(range_type())
    }

    /// Scalar `range` inference for the dtype-inferred family. Upstream's
    /// `range[dtype: DType, //](...)` overloads are infer-only — there is no
    /// explicit-argument spelling — so the linked Int overload set cannot
    /// host them as source defs. Called only after ordinary overload
    /// selection found no match; returns `None` when no argument names a
    /// concrete non-Int scalar, so the ordinary no-match error stands. On
    /// success the call is spelled as the construction of the linked range
    /// struct at the dtype (`SemanticAdjustment::SpelledConstruction`), typed
    /// as any construction is, and the checked arena hands HIR that
    /// construction in the call's place.
    pub(super) fn infer_scalar_range(
        &self,
        span: &mojito_common::token::SourceSpan,
        args: &[Expr],
    ) -> Result<Option<Ty>, TypeError> {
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
            let this = match ty.kind() {
                kind if kind.is_float64() => {
                    triggered = true;
                    Some(Dtype::Float64)
                }
                kind if kind.is_int() => Some(Dtype::Int),
                kind if kind.is_uint() => Some(Dtype::UInt),
                kind if kind.is_numeric_literal() => None,
                // Not a scalar-range shape at all (a symbolic lane included);
                // the ordinary no-matching-overload diagnostic stands.
                _ => match scalar_simd_dtype(ty) {
                    Some(dtype) => {
                        triggered = true;
                        Some(dtype)
                    }
                    None => return Ok(None),
                },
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
                    found: ty.to_string(),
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
        let lane = simd_ty(dtype, 1);
        for ty in &tys {
            if !splats_to(ty, &SimdDtype::Known(dtype)) {
                return Err(TypeError::TypeMismatch {
                    expected: lane.to_string(),
                    found: ty.to_string(),
                    context: "range argument".to_string(),
                });
            }
        }
        let family = if dtype.is_float() {
            LangItem::FloatStridedRange.name()
        } else {
            mojito_types::types::SCALAR_RANGE_FAMILY[args.len() - 1].name()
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
        let dtype_argument = mojito_types::types::dtype_value(dtype)
            .materialize(span.span)
            .ok_or_else(|| {
                TypeError::InvariantViolation(format!(
                    "range dtype '{}' has no spelling",
                    dtype.name()
                ))
            })?;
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
        self.record_spelled_construction(&sugar, construction, &ty)?;
        Ok(Some(ty))
    }

    /// The result of the `std.math` operation `method` on a concrete struct
    /// `ty`, which upstream's library function reaches only through its
    /// `trait_name` bound. `None` for a type that is no struct.
    fn struct_operation(
        &self,
        ty: &Ty,
        trait_name: &str,
        method: &str,
        args: &[&Ty],
    ) -> Option<Result<Ty, TypeError>> {
        if !ty.kind().is_non_pointer_struct() {
            return None;
        }
        if !self.conforms_to(ty, trait_name) {
            return Some(Err(TypeError::TraitNotSatisfied {
                param: "T".to_string(),
                ty: ty.to_string(),
                trait_name: trait_name.to_string(),
                reason: self.trait_failure_reason(ty, trait_name),
            }));
        }
        self.struct_dunder(ty, method, args)
    }
}
