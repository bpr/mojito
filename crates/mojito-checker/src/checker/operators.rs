//! Operator, SIMD-construction, and pointer-construction type inference
//! for the checker. Extracted from `checker.rs`; see `docs/symbol-map.md`.

use super::traits::RegisterPassability;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_checked::checked::{
    AddressOp, CheckedCallArgumentSource, CheckedCallContract, CheckedCompareLink, DecidedOp,
};
use mojito_dialect::kgen::types::StringType;
use mojito_dialect::lit::types::RefType;

/// The type two merging values share, as upstream's `findCommonType`
/// reports it.
pub(super) enum CommonType {
    Common(AstType),
    /// Each value converts to the other's type, or the two convert to
    /// different materialization targets.
    Ambiguous,
    /// No step finds a type both values convert to.
    Incompatible,
}

impl CommonType {
    /// The common type, or the merge's error over the `left` and `right`
    /// value types.
    pub(super) fn into_result(
        self,
        printer: PrinterContext<'_>,
        left: AstType,
        right: AstType,
    ) -> Result<AstType, TypeError> {
        match self {
            Self::Common(ty) => Ok(ty),
            Self::Ambiguous => Err(TypeError::AmbiguousMerge {
                left: left.display(printer).to_string(),
                right: right.display(printer).to_string(),
            }),
            Self::Incompatible => Err(TypeError::IncompatibleMerge {
                left: left.display(printer).to_string(),
                right: right.display(printer).to_string(),
            }),
        }
    }
}

impl Checker<'_> {
    /// Whether `ty` is an archetype whose methods its bounds' requirements
    /// declare ([`Self::refined_bound`]): a type parameter, an associated
    /// projection of one, or a conditional type whose condition is still open.
    pub(super) fn is_bound_archetype(&self, ty: &Ty) -> bool {
        let ty = self.asked(ty);
        ty.is_type_parameter(self.ctx) || ty.is_associated(self.ctx) || ty.is_conditional(self.ctx)
    }

    pub(super) fn infer_prefix(
        &self,
        span: &SourceSpan,
        op: PrefixOp,
        operand: &Expr,
    ) -> Result<Ty, TypeError> {
        let operand_ty = self.infer(operand)?;
        let t = self.held_type(operand_ty)?;
        // `-x`, `~x`, and `+x` over a `SIMD` or a `Bool` are its declared
        // `x.__neg__()`, `x.__invert__()`, and `x.__pos__()`, as upstream's
        // `UnaryOpNode::emitArith` emits them.
        if op != PrefixOp::Not
            && self.declared_receiver_member(&t, op.dunder()).is_some()
            && let Some(ty) =
                self.infer_operator_method_call(span, operand, &t, op.dunder(), &[])?
        {
            return Ok(ty);
        }
        match (op, t.kind()) {
            // The pin accepts `+2.5` though `FloatLiteral` declares no
            // `__pos__`: a literal's `+x` is the literal itself.
            (PrefixOp::Pos, kind) if kind.is_numeric_literal() => return Ok(t),
            (PrefixOp::Not, kind) if kind.is_bool() => return Ok(Ty::bool()),
            // A numeric scalar is `Boolable`: `not n` over an `Int`, or
            // `not (a == b)` over `UInt64`s.
            (PrefixOp::Not, _) if is_numeric(&t) || is_scalar_simd(&t) => {
                self.record_truthiness(operand, operand_ty)?;
                return Ok(Ty::bool());
            }
            _ => {}
        }
        // `-x` and `~x` over a type parameter or a projection are the calls
        // `x.__neg__()` and `x.__invert__()` of the requirement its bounds
        // declare, as any method call through a bound is.
        if op != PrefixOp::Not
            && self.is_bound_archetype(&t)
            && let Some(ty) =
                self.infer_operator_method_call(span, operand, &t, op.dunder(), &[])?
        {
            return Ok(ty);
        }
        // A user struct's `-x`, `~x`, and `+x` are its dunder calls
        // `x.__neg__()`, `x.__invert__()`, and `x.__pos__()`, as upstream's
        // `UnaryOpNode::emitArith` emits them.
        if op != PrefixOp::Not
            && self.is_checked_struct(&t)
            && let Some(ty) =
                self.infer_operator_method_call(span, operand, &t, op.dunder(), &[])?
        {
            return Ok(ty);
        }
        // `not x` is `not x.__bool__()`, its operand's truthiness test,
        // raising what `__bool__` raises.
        if op == PrefixOp::Not
            && (self.param_has_bound(operand_ty, LangItem::Boolable.linked())
                || self.struct_dunder(&t, op.dunder(), &[]).is_some())
        {
            self.record_truthiness(operand, operand_ty)?;
            return Ok(Ty::bool());
        }
        Err(TypeError::BadOperator {
            op: op.symbol().to_string(),
            operands: t.to_string(),
        })
    }

    #[allow(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "TODO: split this pass"
    )]
    pub(super) fn infer_infix(
        &self,
        span: Option<SourceSpan>,
        op: InfixOp,
        left: &Expr,
        right: &Expr,
    ) -> Result<Ty, TypeError> {
        use InfixOp::{
            Add, And, BitAnd, BitOr, BitXor, Div, Eq, FloorDiv, Ge, Gt, In, Le, Lt, Mod, Mul, Ne,
            NotIn, Or, Pow, Shl, Shr, Sub,
        };

        if matches!(op, And | Or) {
            return self.infer_short_circuit(span, op, left, right);
        }
        // An element of an unbound pack takes its operators from its bounds.
        let lt = self.held_type(self.chain_operand_ty(left)?)?;
        // A leading-dot right operand has no type of its own, so only the
        // left operand's dunder can take it, its parameter typing it, as
        // upstream tries no reflected dunder for an untyped operand.
        if let Some(span) = &span
            && super::inference::contextual_root_span(right).is_some()
            && self.is_checked_struct(&lt)
        {
            return self
                .infer_operator_call(span, op, left, right, &lt, None)?
                .ok_or_else(|| TypeError::BadOperator {
                    op: op.symbol().to_string(),
                    operands: format!("{lt} and a leading-dot operand"),
                });
        }
        let rt = self.held_type(self.chain_operand_ty(right)?)?;
        let rt = self.simd_length_operand(right, &lt, rt)?;
        let rt = self.literal_beside_simd_length(right, op, &lt, rt)?;
        // A trait or a type binder read as a value calls the operator's
        // method on its metatype, which implements none.
        if mojito_types::types::is_metatype(&lt)
            && let Some(dunder) = op.dunder()
        {
            return Err(TypeError::MatchPattern(format!(
                "'{lt}' does not implement the '{dunder}' method"
            )));
        }

        // Membership `in` / `not in` — the right operand is a container.
        if matches!(op, In | NotIn) {
            return self.infer_membership(span, op, left, right, &lt, &rt);
        }
        // `+`, `-`, `*`, `/`, `//`, `**`, the bitwise operators, the shifts,
        // and the comparisons beside a `SIMD` operand, a scalar's included, are
        // `SIMD`'s declared dunders, `a.__add__(b)` else the reflected
        // `b.__radd__(a)`, as upstream's `emitBinOpCall` resolves them. A
        // comparison's literal left operand materializes to its default type
        // (`Int`, `Float64`), whose dunder takes the right one; when it takes
        // none, the literal itself is the argument of the right operand's
        // mirrored comparison (`0 < x` is `x.__gt__(0)`, as upstream's
        // `getReflectedComparisonSpecialFunction` names it). In a
        // compile-time position the comparison's
        // value is that dunder folded (`infix_value`), which asserts nothing.
        // An unlinked program (a phase test's) declares no `SIMD`, so its
        // scalar comparisons stay the built-in ones below.
        let pointer_or_archetype = |ty: &Ty| ty.is_pointer() || self.is_bound_archetype(ty);
        let comparison = matches!(op, Eq | Ne | Lt | Gt | Le | Ge);
        if let Some(span) = &span
            && (matches!(
                op,
                Add | Sub | Mul | Div | FloorDiv | Mod | Pow | BitAnd | BitOr | BitXor | Shl | Shr
            ) || (comparison && self.declares_lang_struct(LangItem::Simd)))
            && (lt.is_simd() || rt.is_simd())
            && !pointer_or_archetype(&lt)
            && !pointer_or_archetype(&rt)
        {
            let receiver = if comparison {
                mojito_types::types::default_literal(&lt)
            } else {
                lt.clone()
            };
            if receiver == lt {
                return self
                    .infer_operator_call(span, op, left, right, &receiver, Some(&rt))?
                    .ok_or_else(|| self.bad_infix_operator(op, &receiver, &rt));
            }
            let before = self.record_at(left.source_span()).operation.clone();
            self.record_literal_materializations(
                left,
                self.type_handle(&lt)?,
                self.type_handle(&receiver)?,
            )?;
            if let Some(dunder) = op.dunder()
                && let Some(ty) = self.infer_operator_method_call(
                    span,
                    left,
                    &receiver,
                    dunder,
                    std::slice::from_ref(right),
                )?
            {
                return Ok(ty);
            }
            self.record_at(left.source_span()).operation = before;
            return self
                .infer_reflected_operator_call(span, op, left, right, &rt)?
                .ok_or_else(|| self.bad_infix_operator(op, &receiver, &rt));
        }
        // An operator beside a `Bool` is `Bool`'s declared dunder,
        // `a.__and__(b)` else the reflected `b.__rand__(a)`, as upstream's
        // `emitBinOpCall` resolves it. In a compile-time position its value
        // is the shared folder's (`infix_value`).
        let declares = |ty: &Ty, dunder: Option<&str>| {
            ty.is_bool()
                && dunder.is_some_and(|dunder| self.declared_receiver_member(ty, dunder).is_some())
        };
        if let Some(span) = &span
            && (declares(&lt, op.dunder()) || declares(&rt, op.reflected_dunder()))
        {
            return self
                .infer_operator_call(span, op, left, right, &lt, Some(&rt))?
                .ok_or_else(|| self.bad_infix_operator(op, &lt, &rt));
        }
        // An operator over two literals is the left literal's declared
        // dunder, `a.__add__(b)`, as upstream's `emitBinOpCall` resolves
        // it, so its type carries the value the dunder's attribute folds
        // (`2 + 3` is `IntLiteral[5]`).
        // In a compile-time position its value is the shared folder's
        // (`infix_value`).
        if let Some(span) = &span
            && let Some(ty) = self.infer_literal_operator(span, op, left, right, &lt, &rt)?
        {
            return Ok(ty);
        }
        // `IntLiteral.__pow__` takes only an exponent its `where` clause
        // admits, and no `Int` power stands in for a rejected one: the
        // pair is that call's error.
        if matches!(op, Pow) && lt.is_int_literal() && rt.is_int_literal() {
            let call = super::initializer_list::spelled_node(
                left,
                u32::MAX,
                ExprKind::MethodCall {
                    object: Box::new(left.clone()),
                    method: "__pow__".to_string(),
                    args: vec![right.clone()],
                    kwargs: Vec::new(),
                },
                left.span,
            );
            return Err(self
                .probe(|| self.infer(&call))
                .err()
                .unwrap_or_else(|| self.bad_infix_operator(op, &lt, &rt)));
        }
        // An operator over a type parameter or a projection is the call of
        // the requirement its bounds (or an assumed conformance) declare,
        // `a.__add__(b)`, else the right operand's reflected `b.__radd__(a)`,
        // as upstream's `emitBinOpCall` resolves it through any method
        // call's lookup.
        if let Some(span) = &span
            && (self.is_bound_archetype(&lt) || self.is_bound_archetype(&rt))
            && let Some(ty) = self.infer_operator_call(span, op, left, right, &lt, Some(&rt))?
        {
            return Ok(ty);
        }

        // `common` is the unified numeric type when both operands are numeric
        // (literals coerced as needed), else None.
        let (left_handle, right_handle) = (self.type_handle(&lt)?, self.type_handle(&rt)?);
        let common = common_numeric(self.ctx, left_handle, right_handle);
        if let Some(target) = common.filter(|target| target.is_scalar_simd(self.ctx)) {
            self.record_literal_materializations(left, left_handle, target)?;
            self.record_literal_materializations(right, right_handle, target)?;
        }
        let common = common.map(|common| self.held_type(common)).transpose()?;
        // A literal beside a scalar whose lane dtype is still a parameter
        // (`a + 1.5` over `a: Scalar[dt]`) materializes to that scalar, as it
        // does beside a closed one: the instance's lane decides the value.
        if common.is_none() {
            for (literal, literal_ty, lane) in [(right, &rt, &lt), (left, &lt, &rt)] {
                if let Some((dtype, width)) = lane.as_simd()
                    && width == SimdWidth::Known(1)
                    && dtype.is_symbolic()
                    && literal_ty.kind().is_numeric_literal()
                    && splats_to(literal_ty, &dtype)
                {
                    self.record_literal_materializations(
                        literal,
                        self.type_handle(literal_ty)?,
                        self.type_handle(lane)?,
                    )?;
                }
            }
        }
        // A float literal's `**` is `Float64`'s `__pow__` (`4.0 ** 0.5`), its
        // left operand materialized, as upstream's `FloatLiteral` declares
        // none; an `IntLiteral` pair's is `IntLiteral.__pow__` above.
        if let Some(span) = &span
            && matches!(op, Pow)
            && common.as_ref().is_some_and(Ty::is_float_literal)
            && self.declares_lang_struct(LangItem::Simd)
        {
            let receiver = mojito_types::types::default_literal(&lt);
            self.record_literal_materializations(
                left,
                self.type_handle(&lt)?,
                self.type_handle(&receiver)?,
            )?;
            return self
                .infer_operator_call(span, op, left, right, &receiver, Some(&rt))?
                .ok_or_else(|| self.bad_infix_operator(op, &receiver, &rt));
        }
        // A literal pair no dunder takes (`2 < 2.5`, `7 // 2.5`) materializes
        // its left operand to its default type and calls that type's dunder,
        // which the pin selects before the right literal's reflected one
        // (`2 < 2.5` fails `Int(2.5)`'s assert rather than calling
        // `FloatLiteral.__gt__`).
        if let Some(span) = &span
            && numeric_literals(&lt, &rt)
            && self.declares_lang_struct(LangItem::Simd)
        {
            let receiver = mojito_types::types::default_literal(&lt);
            self.record_literal_materializations(
                left,
                self.type_handle(&lt)?,
                self.type_handle(&receiver)?,
            )?;
            return self
                .infer_operator_call(span, op, left, right, &receiver, Some(&rt))?
                .ok_or_else(|| self.bad_infix_operator(op, &receiver, &rt));
        }
        let result = match op {
            // Two literals concatenate through `StringLiteral.__add__`, except
            // in an unlinked program (a phase test's), whose two texts
            // concatenate here as the declared dunder's `#pop.string_concat`.
            Add if lt.is_string_literal()
                && rt.is_string_literal()
                && self.declared_receiver_member(&lt, "__add__").is_none() =>
            {
                Some(self.concatenated_literal(&lt, &rt)?)
            }
            // `%` and `/` over concrete operands keep their common type.
            Mod | Div => common,
            // Ordering between numbers.
            Lt | Gt | Le | Ge if common.is_some() => Some(Ty::bool()),
            // Equality: between numbers (any common type), or equal non-numeric
            // scalars (`None`, and a `Bool` in an unlinked program, which
            // declares no `Bool`). A string literal compares through
            // `StringLiteral`'s dunders, except in an unlinked program (a
            // phase test's), which declares none.
            Eq | Ne
                if common.is_some()
                    || (lt == rt && is_scalar(&lt) && !lt.is_string_literal())
                    || (lt.is_string_literal()
                        && rt.is_string_literal()
                        && self.declared_receiver_member(&lt, "__eq__").is_none()) =>
            {
                Some(Ty::bool())
            }
            _ => None,
        };
        if let Some(ty) = result {
            return Ok(ty);
        }
        let Some(span) = span else {
            return Err(self.bad_infix_operator(op, &lt, &rt));
        };
        if let Some(ty) = self.infer_operator_call(&span, op, left, right, &lt, Some(&rt))? {
            return Ok(ty);
        }
        Err(self.bad_infix_operator(op, &lt, &rt))
    }

    /// The common type of two values `lt` and `rt` merging into one result,
    /// as upstream's `findCommonType` finds it, in its order: equal types;
    /// the `contextual` type when both convert to it; the one type the
    /// other value converts to, ambiguous when each converts to the other;
    /// else the materialization target the other value converts to (the
    /// `Int` of `1 if c else 2`), ambiguous when both convert to different
    /// targets (`1 if c else 2.5`). Upstream's meta-type bound merge and
    /// `__merge_with__` steps are not modeled: no bundled struct declares
    /// `__merge_with__`.
    pub(super) fn common_type(
        &self,
        lt: AstType,
        rt: AstType,
        contextual: Option<AstType>,
    ) -> Result<CommonType, TypeError> {
        if lt.is_equal_canon(self.ctx, rt) {
            return Ok(CommonType::Common(lt));
        }
        if let Some(expected) = contextual
            && self.converts_implicitly(lt, expected)?
            && self.converts_implicitly(rt, expected)?
        {
            return Ok(CommonType::Common(expected));
        }
        match (
            self.converts_implicitly(lt, rt)?,
            self.converts_implicitly(rt, lt)?,
        ) {
            (true, true) => return Ok(CommonType::Ambiguous),
            (true, false) => return Ok(CommonType::Common(rt)),
            (false, true) => return Ok(CommonType::Common(lt)),
            (false, false) => {}
        }
        let left_target = self.merge_target(lt);
        let right_target = self.merge_target(rt);
        let right_converts = match left_target {
            Some(target) => self.converts_implicitly(rt, target)?,
            None => false,
        };
        let left_converts = match right_target {
            Some(target) => self.converts_implicitly(lt, target)?,
            None => false,
        };
        Ok(match (left_target, right_target) {
            (Some(left), Some(right)) if right_converts && left_converts => {
                if left.is_equal_canon(self.ctx, right) {
                    CommonType::Common(left)
                } else {
                    CommonType::Ambiguous
                }
            }
            (Some(left), _) if right_converts => CommonType::Common(left),
            (_, Some(right)) if left_converts => CommonType::Common(right),
            _ => CommonType::Incompatible,
        })
    }

    /// Merge two values into one result as upstream's
    /// `coerceTypesToEachOther` does: find their [`Self::common_type`],
    /// record each value's conversion to it, and in a run-time context
    /// materialize a nonmaterializable common type (two equal literals
    /// merge at `Int`, `1 if c else 1.0` at `Float64`), each value then
    /// converting straight to the target.
    pub(super) fn coerce_to_each_other(
        &self,
        left: &Expr,
        lt: AstType,
        right: &Expr,
        rt: AstType,
        contextual: Option<AstType>,
    ) -> Result<CommonType, TypeError> {
        let common = match self.common_type(lt, rt, contextual)? {
            CommonType::Common(common) => common,
            failed => return Ok(failed),
        };
        let ty = match self.merge_target(common) {
            Some(target) if self.crosses_to_runtime() => target,
            _ => common,
        };
        for (value, value_ty) in [(left, lt), (right, rt)] {
            if !value_ty.is_equal_canon(self.ctx, ty) {
                self.record_implicit_conversion(value, value_ty, ty)?;
            }
        }
        Ok(CommonType::Common(ty))
    }

    /// Whether a value of type `from` converts implicitly to `to`, as a
    /// merge asks it: by coercion or a declared `@implicit` constructor. A
    /// type parameter is rigid in its body, so a value converts to it only
    /// by being of it.
    pub(super) fn converts_implicitly(
        &self,
        from: AstType,
        to: AstType,
    ) -> Result<bool, TypeError> {
        if to.is_type_parameter(self.ctx) {
            return Ok(from.is_equal_canon(self.ctx, to));
        }
        Ok(self.value_coerces(from, to)
            || self.implicit_conversion_target((from, None), to)?.is_some())
    }

    /// The type a merged value of `ty` materializes to: its
    /// `@__nonmaterializable` target, a numeric literal's default type on
    /// a seam that links no literal struct.
    pub(super) fn merge_target(&self, ty: AstType) -> Option<AstType> {
        self.materialization_target(ty).or_else(|| {
            ty.is_numeric_literal(self.ctx)
                .then(|| ty.default_literal(self.ctx))
        })
    }

    /// Type `left and right` or `left or right` as upstream's `emitAndOr`
    /// does: the left operand is tested through its `__bool__` call,
    /// a truthiness test of it where it is not a `Bool`, and the result is
    /// the operand the test selects. Operands with a common type
    /// ([`Self::coerce_to_each_other`]) yield that type (`n or 2` is an
    /// `Int`), each place operand copied into the result; operands with
    /// none, an ambiguous merge included (`0 or 2.5`), are each converted
    /// to `Bool`, which is then the result, and
    /// read in place for the conversion. A left operand converting to the
    /// common type is tested at its own type and converted in its arm.
    fn infer_short_circuit(
        &self,
        span: Option<SourceSpan>,
        op: InfixOp,
        left: &Expr,
        right: &Expr,
    ) -> Result<Ty, TypeError> {
        let lt = self.infer(left)?;
        let rt = self.infer(right)?;
        if lt.is_bool(self.ctx) && rt.is_bool(self.ctx) {
            self.record_constant_condition(left);
            return Ok(Ty::bool());
        }
        let Some(span) = span else {
            return Err(self.bad_infix_operator(op, &self.held_type(lt)?, &self.held_type(rt)?));
        };
        let context = format!("operand of '{}'", op.symbol());
        let CommonType::Common(ty) = self.coerce_to_each_other(left, lt, right, rt, None)? else {
            self.expect_bool(left, &context)?;
            self.expect_bool(right, &context)?;
            return Ok(Ty::bool());
        };
        if self.condition_truthiness(lt, &context)? {
            self.record_truthiness(left, lt)?;
        }
        self.record_folded_literal(left, lt);
        for (operand, operand_ty) in [(left, lt), (right, rt)] {
            self.copy_selected_place(operand, operand_ty, &context)?;
        }
        if self.register_passability(ty) == RegisterPassability::Proven {
            self.record_at(span).register_passable_result = true;
        }
        self.held_type(ty)
    }

    /// Record operand `operand` as the literal its arithmetic folds to
    /// (`c - 3` of a `comptime c = 3`), as upstream's parser folds one, so its
    /// truth is a constant's.
    fn record_folded_literal(&self, operand: &Expr, ty: AstType) {
        if !ty.is_int_literal(self.ctx)
            || !matches!(operand.kind, ExprKind::Infix(..) | ExprKind::Prefix(..))
            || !self.crosses_to_runtime()
        {
            return;
        }
        if let Ok(value) = self.compile_dependent_ct_expr(operand)
            && value.as_constant().is_some()
        {
            self.record_param_read(operand.source_span(), value, None);
        }
    }

    /// The type a right `SIMDLength` operand takes beside a left `lt`:
    /// beside a SIMD operand, that operand's type, and after a literal, which
    /// materializes to `Int`, `Int`, through upstream's `@implicit
    /// SIMD.__init__(SIMDLength)`, so the left operand's dunder takes it
    /// (`n * w`, `2 * w`). `rt` itself for any other pair.
    fn simd_length_operand(&self, right: &Expr, lt: &Ty, rt: Ty) -> Result<Ty, TypeError> {
        if !mojito_types::types::is_simd_length(&rt) {
            return Ok(rt);
        }
        let target = match lt.kind() {
            kind if kind.is_simd() => lt.clone(),
            kind if kind.is_int_literal() => Ty::int(),
            _ => return Ok(rt),
        };
        let (from, to) = (self.type_handle(&rt)?, self.type_handle(&target)?);
        Ok(if self.record_implicit_conversion(right, from, to)? {
            target
        } else {
            rt
        })
    }

    /// The type a right literal operand takes after a left `SIMDLength`
    /// whose struct declares no dunder for `op`: `Int`, its default
    /// materialization, whose reflected dunder takes the left operand
    /// through upstream's `@implicit SIMD.__init__(SIMDLength)` (`n // 2`
    /// is `Int(2).__rfloordiv__(n)`). `rt` itself for any other pair.
    fn literal_beside_simd_length(
        &self,
        right: &Expr,
        op: InfixOp,
        lt: &Ty,
        rt: Ty,
    ) -> Result<Ty, TypeError> {
        if !mojito_types::types::is_simd_length(lt)
            || !rt.is_int_literal()
            || op.reflected_dunder().is_none()
            || op
                .dunder()
                .is_some_and(|dunder| self.declared_receiver_member(lt, dunder).is_some())
        {
            return Ok(rt);
        }
        self.record_literal_materializations(
            right,
            self.type_handle(&rt)?,
            AstType::int(self.ctx),
        )?;
        Ok(Ty::int())
    }

    /// Type a chained comparison `a < b < c`: each adjacent pair must
    /// compare to a `Bool`, as a single comparison does, and each link is
    /// its dunder's call. The chain's record holds, per link, the dunder
    /// that link selected ([`CheckedCompareLink`]): `infer_infix` records
    /// it at the chain's own occurrence, as it would at a lone operator,
    /// and the link takes it from there. A middle operand is evaluated once,
    /// unconverted, and each of its two links converts it as that link's
    /// dunder binds it, as upstream's call binding converts an argument per
    /// call: the link takes the conversion its check recorded at the middle
    /// (`0 <= n < w`, whose `n: SIMDLength` the first link converts to `Int`
    /// and the second does not). Every operand a link's dunder
    /// reads is read in place, and a temporary end is its link's read
    /// temporary, destroyed once that link's dunder returns. Only the first
    /// middle operand outlives its link: right after the first link it
    /// becomes an owned temporary for the second, so a place there is
    /// copied, which demands `ImplicitlyCopyable` of it; a temporary or a
    /// `^` is already owned. Later middles are read in place by both of
    /// their links. Every middle is the chain's, not a link's temporary.
    /// That first middle's temporary is an rvalue, so the second link's
    /// `mut self` cannot bind it, as upstream's call binding rejects any
    /// temporary at a mutable argument. Each link keeps the interior
    /// invalidations its own call makes, as upstream's call carries its
    /// effects.
    pub(super) fn infer_compare_chain(
        &self,
        span: SourceSpan,
        first: &Expr,
        rest: &[(InfixOp, Expr)],
    ) -> Result<Ty, TypeError> {
        let mut left = first;
        let mut links = Vec::with_capacity(rest.len());
        for (index, (op, right)) in rest.iter().enumerate() {
            let membership = matches!(op, InfixOp::In | InfixOp::NotIn);
            let site = (!membership).then(|| span.clone());
            if !self.infer_infix(site, *op, left, right)?.is_bool() {
                return Err(TypeError::BadOperator {
                    op: op.symbol().to_string(),
                    operands: "a chained comparison must compare to Bool".to_string(),
                });
            }
            let left_adjustments = if index > 0 {
                self.take_middle_conversion(left)
            } else {
                Vec::new()
            };
            let right_adjustments = if index + 1 < rest.len() {
                self.take_middle_conversion(right)
            } else {
                Vec::new()
            };
            let target = self.clear_fact(&span, |facts| facts.overload_target.take());
            let call = self.clear_fact(&span, |facts| facts.selected_call.take());
            self.clear_fact(&span, |facts| facts.declared_result.take());
            let instantiated_args = self
                .clear_fact(&span, |facts| facts.method_instantiation.take())
                .unwrap_or_default();
            let interior_invalidations = self
                .clear_fact(&span, |facts| facts.interior_invalidations.take())
                .unwrap_or_default();
            let reflected = self
                .clear_fact(&span, |facts| {
                    facts
                        .operation
                        .take_if(|op| matches!(**op, DecidedOp::Reflected(_)))
                })
                .is_some();
            if index == 1
                && let Some(dunder) = if reflected {
                    op.right_operand_dunder()
                } else {
                    op.dunder()
                }
                && call.as_deref().is_some_and(|call| {
                    left_convention(call, reflected) == Some(ArgConvention::Mut)
                })
            {
                return Err(TypeError::BadCall {
                    func: dunder.to_string(),
                    reason: "value passed to a mutable argument must be mutable; a chained \
                             comparison's first middle operand is a temporary for its second \
                             link"
                        .to_string(),
                });
            }
            // The method call reads its receiver, the right operand of a
            // reflected link, where it lies through its retained place; a
            // link reads it as an operator operand.
            let receiver_by_value = if call
                .as_ref()
                .is_some_and(|call| reads(call.receiver_convention))
            {
                let receiver = if reflected { right } else { left };
                let receiver_ty = self.chain_operand_ty(receiver)?;
                self.borrow_operator_operand(receiver, receiver_ty);
                !self.memory_only(receiver_ty)
            } else {
                false
            };
            links.push(CheckedCompareLink {
                target,
                call,
                instantiated_args,
                reflected,
                receiver_by_value,
                left_adjustments,
                right_adjustments,
                interior_invalidations,
            });
            left = right;
        }
        for (_, middle) in rest.split_last().map_or(&[][..], |(_, middles)| middles) {
            self.clear_flag(&middle.source_span(), |facts| {
                &mut facts.read_temporary_argument
            });
        }
        if let [(_, middle), _, ..] = rest {
            if self.designates_place(middle) {
                self.demand_chain_middle_copy(middle)?;
            }
            if self.designates_place(middle) || matches!(middle.kind, ExprKind::Transfer(_)) {
                self.demand_chain_middle_destroyable(middle)?;
            }
        }
        self.record_at(span).compare_links = Some(links);
        Ok(Ty::bool())
    }

    /// Take the conversion a chain link's check recorded at `middle`, a
    /// middle operand, off its record, frozen as that link's own
    /// adaptations ([`super::method_calls::call_value_adjustments`]).
    fn take_middle_conversion(
        &self,
        middle: &Expr,
    ) -> Vec<mojito_checked::checked::CheckedCallValueAdjustment> {
        let mut records = self.emitter.borrow_mut();
        let Some(facts) = records.get_mut(&middle.source_span()) else {
            return Vec::new();
        };
        let adjustments = super::method_calls::call_value_adjustments(facts);
        if facts.implicit_conversion.take().is_none()
            && facts.index_normalization.take().is_none()
            && facts.literal_materialization().is_some()
        {
            facts.implicit_operation = None;
        }
        adjustments
    }

    /// Type `left op right` over a struct or a type parameter as upstream's
    /// `emitBinOpCall` does: the receiver `lt`'s dunder call
    /// `left.__op__(right)`, else, when the right operand has a type `rt`, its
    /// reflected dunder call `right.__rop__(left)`, marked reflected so the
    /// emitter still evaluates the operands in source order. A literal
    /// receiver whose own dunder takes no `right` first materializes to its
    /// default type (`Int`, `Float64`), whose dunder is tried before the
    /// reflected one. `None` when none selects a candidate.
    fn infer_operator_call(
        &self,
        span: &SourceSpan,
        op: InfixOp,
        left: &Expr,
        right: &Expr,
        lt: &Ty,
        rt: Option<&Ty>,
    ) -> Result<Option<Ty>, TypeError> {
        if let Some(dunder) = op.dunder()
            && (self.has_operator_methods(lt)
                || self.declared_receiver_member(lt, dunder).is_some())
            && let Some(ty) = self.infer_operator_method_call(
                span,
                left,
                lt,
                dunder,
                std::slice::from_ref(right),
            )?
        {
            return Ok(Some(ty));
        }
        let materialized = mojito_types::types::default_literal(lt);
        if let Some(dunder) = op.dunder()
            && lt.kind().is_numeric_literal()
        {
            let before = self.record_at(left.source_span()).operation.clone();
            self.record_literal_materializations(
                left,
                self.type_handle(lt)?,
                self.type_handle(&materialized)?,
            )?;
            if let Some(ty) = self.infer_operator_method_call(
                span,
                left,
                &materialized,
                dunder,
                std::slice::from_ref(right),
            )? {
                return Ok(Some(ty));
            }
            self.record_at(left.source_span()).operation = before;
        }
        match rt {
            Some(rt) => self.infer_reflected_operator_call(span, op, left, right, rt),
            None => Ok(None),
        }
    }

    /// Type `left op right` as its right operand's reflected method call, as
    /// upstream's `emitBinOpCall` tries it once the left operand's dunder
    /// takes no right one: `right.__radd__(left)` for an arithmetic or bitwise
    /// operator, and for a comparison the mirrored one, `right.__gt__(left)`
    /// for `left < right` ([`InfixOp::right_operand_dunder`]). The call is
    /// marked reflected so the emitter still evaluates the operands in source
    /// order. `None` when no candidate takes `left`.
    fn infer_reflected_operator_call(
        &self,
        span: &SourceSpan,
        op: InfixOp,
        left: &Expr,
        right: &Expr,
        rt: &Ty,
    ) -> Result<Option<Ty>, TypeError> {
        let Some(reflected) = op.right_operand_dunder() else {
            return Ok(None);
        };
        if !self.has_operator_methods(rt) && self.declared_receiver_member(rt, reflected).is_none()
        {
            return Ok(None);
        }
        let ty = self.infer_operator_method_call(
            span,
            right,
            rt,
            reflected,
            std::slice::from_ref(left),
        )?;
        if ty.is_some() {
            self.record_reflected_operator(span.clone(), op);
        }
        Ok(ty)
    }

    /// `StringLiteral[#pop.string_concat<l, r>]` over the two literals'
    /// `value` slots, as upstream's `StringLiteral.__add__` types its
    /// result; closed slots fold to the concatenated text.
    fn concatenated_literal(&self, lt: &Ty, rt: &Ty) -> Result<Ty, TypeError> {
        let (Some(left), Some(right)) = (
            lt.kind().string_literal_value(),
            rt.kind().string_literal_value(),
        ) else {
            return Err(TypeError::InvariantViolation(format!(
                "'{lt} + {rt}' concatenates no two string literals"
            )));
        };
        let context = &self.param_context;
        let slot = |value: &TyArg| {
            value
                .value_expr()
                .ok_or_else(|| ParamError::NotConstant(value.to_string()))
        };
        slot(left)
            .and_then(|left| context.op(ParamOp::StringConcat, &[left, slot(right)?]))
            .map(|value| Ty::string_literal_at(TyArg::expr(value)))
            .map_err(param_error)
    }

    /// `left op right` over two value-carrying literals as the declared
    /// dunder of the left one, with no materialization; `None` when it
    /// declares none that takes the right operand. Upstream's
    /// `emitBinOpCall` then materializes the left literal, whose `Int` or
    /// `Float64` dunder takes any literal right operand, so a literal
    /// pair never reaches the right literal's reflected dunder (`7 // 2.5`
    /// is `Int.__floordiv__`, not `FloatLiteral.__rfloordiv__`).
    fn infer_literal_operator(
        &self,
        span: &SourceSpan,
        op: InfixOp,
        left: &Expr,
        right: &Expr,
        lt: &Ty,
        rt: &Ty,
    ) -> Result<Option<Ty>, TypeError> {
        let carries_value = |ty: &Ty| ty.kind().is_numeric_literal();
        if !carries_value(lt) || !carries_value(rt) {
            return Ok(None);
        }
        if let Some(dunder) = op.dunder()
            && self.declared_receiver_member(lt, dunder).is_some()
            && let Some(ty) = self.infer_operator_method_call(
                span,
                left,
                lt,
                dunder,
                std::slice::from_ref(right),
            )?
        {
            return Ok(Some(ty));
        }
        Ok(None)
    }

    /// Type a membership test `x in c` / `x not in c` → `Bool`. The container is
    /// a `List[T]`, heterogeneous `Tuple`, or `String` (substring test).
    pub(super) fn infer_membership(
        &self,
        span: Option<SourceSpan>,
        op: InfixOp,
        left: &Expr,
        right: &Expr,
        lt: &Ty,
        rt: &Ty,
    ) -> Result<Ty, TypeError> {
        let nominal_ok = match rt.kind() {
            struct_ty
                if let Some((name, _)) = struct_ty.as_non_pointer_struct()
                    && !self.structs.contains_key(name) =>
            {
                if let Some(element) = list_element(rt).or_else(|| set_element(rt)) {
                    self.converts_by_origins(self.asked(lt), self.asked(element))
                        && self.is_list_equatable(self.asked(element))
                } else if let Some((key, _)) = dict_elements(rt) {
                    self.converts_by_origins(self.asked(lt), self.asked(key))
                        && self.is_list_equatable(self.asked(key))
                } else if let Some(elements) = tuple_elements(rt) {
                    elements.into_iter().any(|element| {
                        self.converts_by_origins(self.asked(lt), self.asked(element))
                            && self.is_list_equatable(self.asked(element))
                    })
                } else {
                    false
                }
            }
            _ => false,
        };
        let ok = nominal_ok
            || if self.asked(rt).storage_elements(self.ctx).is_some() {
                self.is_storage_equatable(self.asked(lt))
            } else {
                rt.is_string_literal() && lt.is_string_literal()
            };
        if ok {
            return Ok(Ty::bool());
        }
        // `x in c` on a user struct, or on a `SIMD` whose struct declares it,
        // dispatches to the container's `__contains__` (`c.__contains__(x)`),
        // which must return `Bool`.
        if let Some(span) = span
            && (rt
                .kind()
                .as_non_pointer_struct()
                .is_some_and(|(name, _)| self.structs.contains_key(name))
                || self.declared_receiver_member(rt, "__contains__").is_some())
        {
            let ret = self.infer_method_call(
                &span,
                right,
                "__contains__",
                MethodCallArguments::ordinary(std::slice::from_ref(left), &[]),
            )?;
            return require_dunder_ret(ret, &Ty::bool(), "__contains__");
        }
        if let Some(r) = self.struct_dunder(rt, "__contains__", &[lt]) {
            return r.and_then(|ret| require_dunder_ret(ret, &Ty::bool(), "__contains__"));
        }
        Err(TypeError::BadOperator {
            op: op.symbol().to_string(),
            operands: format!("{lt} and {rt}"),
        })
    }

    /// Record the value of `expr`, the operator `left op right` over a
    /// `SIMD` vector, as the node's parameter value: upstream's builtin
    /// dunder folded (`infix_value`), whose `comptime assert` the fold
    /// drops, never an operator over lanes. A compile-time position folds
    /// a comparison; a run-time one folds an operator whose builtin dunder
    /// asserts ([`Self::record_folded_simd_operation`]).
    pub(super) fn record_folded_simd_operator(
        &self,
        expr: &Expr,
        op: InfixOp,
        left: &Expr,
        right: &Expr,
    ) {
        use InfixOp::{Eq, Ge, Gt, Le, Lt, Ne};
        let folds = if self.crosses_to_runtime() {
            op.dunder()
                .is_some_and(|dunder| self.spells_asserting_builtin(dunder))
        } else {
            matches!(op, Eq | Ne | Lt | Gt | Le | Ge)
        };
        if folds {
            self.record_folded_simd_operation(expr, &[left, right], false);
        }
    }

    /// Record the value of `expr`, the run-time prefix operator `op operand`
    /// over a `SIMD` vector, as the node's parameter value: upstream's
    /// builtin dunder (`__neg__`, `__invert__`, `__pos__`) folded over its
    /// parameter operand, whose `comptime assert` the fold drops, as
    /// [`Self::record_folded_simd_operator`] folds an infix one. `+`'s fold
    /// is its operand, which may be an application.
    pub(super) fn record_folded_simd_prefix(&self, expr: &Expr, op: PrefixOp, operand: &Expr) {
        if op != PrefixOp::Not
            && self.crosses_to_runtime()
            && self.spells_asserting_builtin(op.dunder())
        {
            self.record_folded_simd_operation(expr, &[operand], op == PrefixOp::Pos);
        }
    }

    /// Record at `span` the `comptime assert Self.length == 1, message` of
    /// the builtin `SIMD` dunder or constructor applied there, over `width`
    /// lanes, for each reached instance to judge, its `Bool` value the
    /// lanes' `==` with `1` as the pin's parameter emitter builds it. A
    /// width-one application holds it already, and a compile-time position
    /// folds the application, dropping it, as the pin's fold of a builtin
    /// call does.
    pub(super) fn record_instance_assertion(
        &self,
        span: &SourceSpan,
        width: &SimdWidth,
        message: &str,
    ) -> Result<(), TypeError> {
        if matches!(width, SimdWidth::Known(1)) || self.comptime_positions.get() != 0 {
            return Ok(());
        }
        let context = &self.param_context;
        let lanes = width.lanes(context).map_err(param_error)?;
        let value = context
            .constant(CtValue::Int(1))
            .and_then(|one| context.infix(InfixOp::Eq, &lanes, &one))
            .map_err(param_error)?;
        self.record_instance_constraint(span, value, message);
        Ok(())
    }

    /// Record at `span` the assertion whose `Bool` parameter value is
    /// `value`, failing with `message`, for each reached instance to judge,
    /// once.
    pub(super) fn record_instance_constraint(
        &self,
        span: &SourceSpan,
        value: ParamExpr,
        message: &str,
    ) {
        let assertion = (value, message.to_string());
        let mut record = self.record_at(span.clone());
        let assertions = record.instance_assertions.get_or_insert_with(Vec::new);
        if !assertions.contains(&assertion) {
            assertions.push(assertion);
        }
    }

    /// Type upstream's `__get_mvalue_as_litref(place)`: the `!lit.ref` of a
    /// place, whose origin is the place and whose address space is the
    /// place's, as upstream's `Pointer.__init__(to=)` body takes it.
    pub(super) fn infer_mvalue_as_litref(
        &self,
        span: SourceSpan,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<Ty, TypeError> {
        let ([value], [], []) = (args, kwargs, param_args) else {
            return Err(TypeError::BadCall {
                func: "__get_mvalue_as_litref".to_string(),
                reason: "expected exactly one place argument".to_string(),
            });
        };
        self.infer_place_address(span, value).map(Ty::lit_ref)
    }

    /// Type upstream's address builtins `__get_litref_as_mvalue(r)`,
    /// `__get_address_as_owned_value(k)`, and
    /// `__get_address_as_uninit_lvalue(k)` read as a value at `call`, when
    /// `name` is one and no binding shadows it. The place a `!lit.ref`
    /// refers to is `r`'s element under `r`'s origin, the reference
    /// `r` already is, recorded as the call's
    /// [`mojito_checked::checked::ImplicitOp::ReadReference`]
    /// ([`Self::litref_reference`]); the owned value a
    /// `!kgen.pointer` holds is the pointee taken out of the address,
    /// leaving it uninitialized, and transferred as a `var` holding it
    /// would be: the call is the builtin node
    /// [`mojito_checked::checked::AddressOp::OwnedValue`] over `k`, as
    /// upstream's parser emits it. As the address carries no origin, it
    /// lends and ends no checked storage. An uninitialized lvalue is only assigned
    /// ([`Self::check_uninit_lvalue_assignment`]): a read of one is the
    /// pin's use of an uninitialized value.
    pub(super) fn infer_address_builtin(
        &self,
        call: &Expr,
        name: &str,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Option<Result<Ty, TypeError>> {
        let litref = match name {
            "__get_litref_as_mvalue" => true,
            "__get_address_as_owned_value" => false,
            UNINIT_LVALUE => {
                if self.binds(name) {
                    return None;
                }
                return Some(
                    self.kgen_pointer_operand(name, param_args, args, kwargs)
                        .and_then(|_| {
                            Err(TypeError::UninitializedUse {
                                var: "(reference value)".to_string(),
                            })
                        }),
                );
            }
            _ => return None,
        };
        if self.binds(name) {
            return None;
        }
        Some(self.infer_spelled_address_builtin(call, name, litref, param_args, args, kwargs))
    }

    /// Record the discard `_ = value` of upstream's
    /// `__get_address_as_owned_value(k)` as the destruction of `k`'s
    /// pointee where it lies: the owned value a discard ends is destroyed
    /// in place, with no move out of the address, so the take becomes
    /// [`mojito_checked::checked::AddressOp::DestroyOwnedValue`] and the
    /// statement binds nothing. Any other `value` is left alone.
    pub(super) fn record_discarded_owned_address_value(&self, value: &Expr) {
        let span = value.source_span();
        let Some(AddressOp::OwnedValue { element }) = self.address_op(&span) else {
            return;
        };
        self.record_address_op(span.clone(), AddressOp::DestroyOwnedValue { element });
        self.record_at(span).ty = Some(Ty::none());
    }

    /// Check `place = value` when `place` is upstream's
    /// `__get_address_as_uninit_lvalue(k)` and no binding shadows the
    /// builtin, returning the element it initializes; `None` for any other
    /// place. The place is the builtin node
    /// [`mojito_checked::checked::AddressOp::UninitLvalue`] over `k`, as
    /// upstream's parser emits it: the value, converted to `k`'s element,
    /// initializes the pointee without destroying what the address held,
    /// and it is built for the slot rather than moved into it, so the
    /// element need not be `Movable`.
    pub(super) fn check_uninit_lvalue_assignment(
        &self,
        place: &Expr,
        value: &Expr,
    ) -> Result<Option<AstType>, TypeError> {
        let ExprKind::Call {
            name,
            param_args,
            args,
            kwargs,
        } = &place.kind
        else {
            return Ok(None);
        };
        if name != UNINIT_LVALUE || self.binds(name) {
            return Ok(None);
        }
        let (_, element) = self.kgen_pointer_operand(name, param_args, args, kwargs)?;
        let held = self.held_type(element)?;
        self.record_address_op(
            place.source_span(),
            AddressOp::UninitLvalue {
                element: held.clone(),
            },
        );
        self.record_at(place.source_span()).ty = Some(held);
        let value_ty = self.infer_in_context(value, element, true)?;
        if !self.record_implicit_conversion(value, value_ty, element)? {
            return Err(TypeError::TypeMismatch {
                expected: element.display(self.printer()).to_string(),
                found: value_ty.display(self.printer()).to_string(),
                context: "assignment target".to_string(),
            });
        }
        if self.is_copyable(value_ty)
            && !self.storage_conversion_borrows_source(value_ty, Some(element))
        {
            self.check_consuming(value, value_ty, "assignment target")?;
        }
        Ok(Some(element))
    }

    /// Record the value of `expr`, an operator over `operands` one of which
    /// is a `SIMD` vector, as the node's parameter value. At run time each
    /// operand is a parameter expression or a builtin callable's
    /// application, as upstream's parser folds a builtin call over
    /// parameter operands ([`Self::record_folded_builtin_call`]), so `a <
    /// SIMD[DType.int32, 4](2)` over a `comptime` vector `a` is `True`
    /// rather than a failed one-lane assertion, while `SIMD[DType.int32,
    /// 4](1, 2, 3, 4)`, no builtin, stays a call. A fold that is its
    /// operand (`folds_to_operand`, `+a`) keeps that operand's application.
    fn record_folded_simd_operation(
        &self,
        expr: &Expr,
        operands: &[&Expr],
        folds_to_operand: bool,
    ) {
        let runtime = self.crosses_to_runtime();
        if runtime && self.reads_run_time_value(expr) {
            return;
        }
        // At run time whether the operation folds is a query: a build it
        // discards leaves no fact behind, a lifted operand among them, as
        // upstream evaluates nothing at compile time it was not asked to.
        // A fold it keeps is built again for its facts.
        let folded = if runtime {
            self.probe(|| self.folded_simd_operation(expr, operands, folds_to_operand, runtime))
                .and_then(|_| self.folded_simd_operation(expr, operands, folds_to_operand, runtime))
        } else {
            self.folded_simd_operation(expr, operands, folds_to_operand, runtime)
        };
        if let Some(value) = folded {
            self.record_member_value(expr.source_span(), value);
        }
    }

    /// The value [`Self::record_folded_simd_operation`] records for `expr`,
    /// if the operation folds.
    fn folded_simd_operation(
        &self,
        expr: &Expr,
        operands: &[&Expr],
        folds_to_operand: bool,
        runtime: bool,
    ) -> Option<ParamExpr> {
        let _position = runtime.then(|| self.comptime_position());
        if runtime
            && !operands.iter().all(|operand| {
                self.compile_dependent_ct_expr(operand).is_ok() || self.applies_builtin(operand)
            })
        {
            return None;
        }
        // An operand may be an application (`SIMD[DType.int32, 4](3)`).
        let _lifting = self.lifting_position();
        let vector = |operand: &Expr| {
            self.compile_dependent_ct_expr(operand)
                .ok()
                .and_then(|built| built.meta().as_value().cloned())
                .is_some_and(|ty| {
                    ty.is_simd() && !mojito_types::types::has_host_scalar_value(ty.kind())
                })
        };
        if !operands.iter().any(|operand| vector(operand)) {
            return None;
        }
        self.compile_dependent_ct_expr(expr).ok().filter(|value| {
            folds_to_operand || !(runtime && matches!(value.kind(), ParamKind::Apply { .. }))
        })
    }

    /// The reference `__get_mvalue_as_litref` takes of `value`, a place,
    /// recording the call at `span` as
    /// [`mojito_checked::checked::AddressOp::MvalueAsLitRef`]: a call's
    /// reference result is that reference, and any other place's is the
    /// `!lit.ref` under the place's `origin` and `mut`.
    fn infer_place_address(
        &self,
        span: SourceSpan,
        value: &Expr,
    ) -> Result<mojito_types::origin::RefTy, TypeError> {
        use mojito_types::origin::{Mutability, Origin, OriginSeg, RefTy};
        let address = |referent: Ty, origin: Origin, mutability: Mutability| {
            self.record_place_address(span.clone(), mutability.known() == Some(true));
            Ok(RefTy {
                referent,
                origin,
                mutability,
                address_space: self.place_address_space(value),
            })
        };
        // The operand is the binding its name resolves to, whatever origin
        // its address takes.
        if matches!(value.kind, ExprKind::Identifier(_)) {
            self.infer(value)?;
        }
        let infer = || self.infer(value).and_then(|ty| self.held_type(ty));
        // A `ref[o]` binding's origin is the binder its clause names, the
        // enclosing struct's (`ref[Self.o] xs`) or the signature's own
        // (`ref[o] self`), as upstream types the binding `!lit.ref<T, o>`:
        // its pointer carries that binder exactly as a `Pointer[T, o]`
        // declares it (upstream's iterator storage `self.src =
        // Pointer(to=xs)`), so the store or return type-checks by identity
        // and the binder later resolves to the caller's source.
        if let ExprKind::Identifier(name) = &value.kind
            && let Some((binder, mutability)) = self.clause_bound_place(value)
        {
            let referent = self
                .lookup_reference_parameter(name)
                .map_or_else(&infer, |reference| Ok(reference.referent))?;
            return address(referent, Origin::Param(binder), mutability);
        }
        // A lent receiver's origin is its own, `origin_of(self)`.
        if let Some(mutability) = self.lent_receiver(value) {
            return address(infer()?, Origin::SelfParam, mutability);
        }
        if let ExprKind::Identifier(name) = &value.kind
            && (self.lookup_ref_binding(name).is_some()
                || self.lookup_reference_parameter(name).is_some())
        {
            // A `ref` binding names a borrowed region, not owned storage, so
            // the minted pointer's origin is the conservative subtree of
            // the reference's origin: the referent is that base or some
            // descendant of it. Subtree staleness (any mutation at or below
            // the base, and the first-write rule) replaces the exact-place
            // loan the owned case gets.
            let reference = self.reference_actual(value)?;
            let held = reference.mutability.clone();
            let (origin, mutability) = match reference.origin {
                Origin::Place(mut place) => {
                    place.path.push(OriginSeg::Subtree);
                    (Origin::Place(place), held)
                }
                binder @ (Origin::Param(_) | Origin::SelfParam) => (
                    Origin::Projected(Box::new(binder), vec![OriginSeg::Subtree]),
                    reference.mutability,
                ),
                // A union of places under one owner (`ref[self.a, self.b]`)
                // designates some descendant of their deepest common base.
                Origin::Union(members) if let Some(place) = union_subtree_place(&members) => {
                    (Origin::Place(place), held)
                }
                other => {
                    return Err(TypeError::Unsupported(format!(
                        "__get_mvalue_as_litref through a 'ref' binding requires a place or \
                         origin-parameter referent; a {other} origin is not supported"
                    )));
                }
            };
            return address(reference.referent, origin, mutability);
        }
        // A call, or a subscript's accessor call, is a place only through
        // the reference its inference records (`w.get()` returning
        // `ref[self.x] Int`); any other operand is a place before it is read.
        let call = matches!(
            value.kind,
            ExprKind::Call { .. }
                | ExprKind::MethodCall { .. }
                | ExprKind::Invoke { .. }
                | ExprKind::Index { .. }
        );
        let inferred = call.then(&infer).transpose()?;
        let origin = self.place_origin(value).map_err(|error| match error {
            TypeError::UndefinedVariable(_) => error,
            _ => TypeError::Unsupported(
                "__get_mvalue_as_litref requires a place expression".to_string(),
            ),
        })?;
        let element = inferred.map_or_else(infer, Ok)?;
        // A place an accessor returns by reference (`t[0]` on a `Tuple`) is
        // the pointer's referent: the handle is retained, never read out.
        let reference = self.infer_reference_value(value);
        if let Some(reference) = &reference {
            self.record_at(value.source_span()).reference_value_use =
                Some(reference.mutability == Mutability::Mutable);
        }
        let mutability = self.place_mutability(value, &origin);
        // A call's reference result is the `!lit.ref` itself, under the
        // origin its callee declares (`p[]` over `Pointer[T, o]` is
        // `ref[o] T`), as upstream's builtin gives an mvalue that already
        // is a reference.
        if call && let Some(reference) = reference {
            self.record_place_address(span, mutability == Mutability::Mutable);
            return Ok(RefTy {
                referent: element,
                ..reference
            });
        }
        address(element, origin, mutability)
    }

    /// Check the address builtin `name` at `call`: the place a `!lit.ref`
    /// operand refers to when `litref`, else a `!kgen.pointer` operand's
    /// take, each the call's builtin node
    /// ([`mojito_checked::checked::AddressOp::LitRefAsMvalue`],
    /// [`mojito_checked::checked::AddressOp::OwnedValue`]).
    fn infer_spelled_address_builtin(
        &self,
        call: &Expr,
        name: &str,
        litref: bool,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<Ty, TypeError> {
        if !litref {
            let (_, element) = self.kgen_pointer_operand(name, param_args, args, kwargs)?;
            let element = self.held_type(element)?;
            self.record_address_op(
                call.source_span(),
                AddressOp::OwnedValue {
                    element: element.clone(),
                },
            );
            return Ok(element);
        }
        let operand = single_address_operand(name, param_args, args, kwargs)?;
        let found = self.infer(operand)?;
        let spelled = found.display(self.printer());
        if !found.isa::<RefType>(self.ctx) {
            return Err(TypeError::InvalidAddressOperand(format!(
                "operand isn't a '!lit.ref' type '{spelled}'"
            )));
        }
        let reference = self.litref_reference(operand, found).ok_or_else(|| {
            TypeError::InvariantViolation(format!("'{spelled}' refers to no place"))
        })?;
        let element = reference.referent.clone();
        self.record_address_op(call.source_span(), AddressOp::LitRefAsMvalue);
        self.record_at(call.source_span()).reference_result = Some(reference);
        Ok(element)
    }

    /// The one operand of the `!kgen.pointer` address builtin `name` and
    /// the type it points to, rejecting any other operand with the pin's message.
    fn kgen_pointer_operand<'e>(
        &self,
        name: &str,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &'e [Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<(&'e Expr, AstType), TypeError> {
        let operand = single_address_operand(name, param_args, args, kwargs)?;
        let found = self.infer(operand)?;
        let element = found.kgen_pointee(self.ctx).ok_or_else(|| {
            TypeError::InvalidAddressOperand(format!(
                "operand must have '!kgen.pointer<T>' type, not '{}'",
                found.display(self.printer())
            ))
        })?;
        Ok((operand, element))
    }

    /// The error an infix operator its operands do not define reports. A KGEN
    /// string is an attribute that implements no operator method.
    fn bad_infix_operator(&self, op: InfixOp, lt: &Ty, rt: &Ty) -> TypeError {
        if self.asked(lt).isa::<StringType>(self.ctx)
            && let Some(method) = op.dunder()
        {
            return TypeError::MatchPattern(format!(
                "'{}' does not implement the '{method}' method",
                mojito_types::types::KGEN_STRING_TYPE_SPELLING
            ));
        }
        TypeError::BadOperator {
            op: op.symbol().to_string(),
            operands: format!("{lt} and {rt}"),
        }
    }

    /// A read dunder binds its operand as a method call binds a read
    /// argument: a named struct place, or a struct element an accessor
    /// returns by reference (`xs[0]` through `List.__getitem__`), is read
    /// where it lies rather than copied out.
    fn borrow_operator_operand(&self, operand: &Expr, ty: AstType) {
        self.borrow_nominal_place_argument(operand, ty);
        self.borrow_parameter_place_argument(operand, ty);
        if matches!(operand.kind, ExprKind::Index { .. })
            && ty
                .non_pointer_struct(self.ctx)
                .is_some_and(|applied| self.structs.contains_key(applied.symbol.as_str()))
            && self.infer_reference_value(operand).is_some()
        {
            self.record_at(operand.source_span())
                .borrowed_read_call_place = true;
        }
    }

    /// Whether `ty` is a struct the program declares, whose operators are
    /// its dunders' method calls.
    fn is_checked_struct(&self, ty: &Ty) -> bool {
        ty.kind()
            .as_non_pointer_struct()
            .is_some_and(|(name, _)| self.structs.contains_key(name))
    }

    /// Whether `ty`'s operators are method calls: a struct the program
    /// declares, or a type parameter or projection whose bounds declare
    /// requirements.
    fn has_operator_methods(&self, ty: &Ty) -> bool {
        self.is_checked_struct(ty) || self.is_bound_archetype(ty)
    }

    /// The type an inferred chain operand takes at its link, as
    /// [`Self::infer_infix`] sees it.
    fn chain_operand_ty(&self, operand: &Expr) -> Result<AstType, TypeError> {
        let ty = self.infer(operand)?;
        Ok(self.capable_type(ty))
    }

    /// A chain's first middle place or `^` becomes the owned temporary its
    /// second link reads, which the body must be able to destroy: one whose
    /// [`Self::destruction_verdict`] denies it is abandoned, as upstream
    /// rejects it.
    fn demand_chain_middle_destroyable(&self, operand: &Expr) -> Result<(), TypeError> {
        let ty = self.infer(operand)?;
        self.check_overwritten_referent("(expression temporary)", ty)
    }

    /// A chain's first middle place is copied into the temporary its
    /// second link reads, as upstream copies it.
    fn demand_chain_middle_copy(&self, operand: &Expr) -> Result<(), TypeError> {
        let ty = self.chain_operand_ty(operand)?;
        if self.is_implicitly_copyable(ty) {
            return Ok(());
        }
        Err(TypeError::ImplicitCopy {
            context: "middle operand of a chained comparison".to_string(),
            transferable: self.is_movable(ty),
            copyable: self.is_copyable(ty),
            ty: ty.display(self.printer()).to_string(),
        })
    }
}

/// Whether both operands are numeric literals.
fn numeric_literals(lt: &Ty, rt: &Ty) -> bool {
    lt.kind().is_numeric_literal() && rt.kind().is_numeric_literal()
}

/// Whether a dunder's convention for one operand reads it.
const fn reads(convention: Option<ArgConvention>) -> bool {
    matches!(convention, None | Some(ArgConvention::Imm))
}

/// The convention a comparison link's dunder call `call` binds its left
/// operand by: its receiver's, or its argument's for a `reflected` link.
fn left_convention(call: &CheckedCallContract, reflected: bool) -> Option<ArgConvention> {
    if reflected {
        call.arguments
            .iter()
            .find(|argument| argument.source == CheckedCallArgumentSource::Positional(0))
            .and_then(|argument| argument.convention)
    } else {
        call.receiver_convention
    }
}

/// The subtree of the deepest common base of a union of places that share one
/// owner, or `None` when a member is not a place or the owners differ.
fn union_subtree_place(
    members: &[mojito_types::origin::Origin],
) -> Option<mojito_types::origin::OriginPlace> {
    use mojito_types::origin::{Origin, OriginPlace, OriginSeg};
    let places = members
        .iter()
        .map(|member| match member.uncast() {
            Origin::Place(place) => Some(place),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let (first, rest) = places.split_first()?;
    if rest.iter().any(|place| place.root != first.root) {
        return None;
    }
    let common = first
        .path
        .iter()
        .enumerate()
        .take_while(|(index, segment)| {
            rest.iter()
                .all(|place| place.path.get(*index) == Some(segment))
        })
        .count();
    let mut path = first.path[..common].to_vec();
    path.push(OriginSeg::Subtree);
    Some(OriginPlace {
        root: first.root,
        path,
    })
}

/// Upstream's builtin naming the uninitialized place a `!kgen.pointer`
/// addresses, which only an assignment initializes.
const UNINIT_LVALUE: &str = "__get_address_as_uninit_lvalue";

/// The one positional operand of the address builtin `name`.
fn single_address_operand<'e>(
    name: &str,
    param_args: &[mojito_ast::ast::ParamArg],
    args: &'e [Expr],
    kwargs: &[mojito_ast::ast::KwArg],
) -> Result<&'e Expr, TypeError> {
    match (args, kwargs, param_args) {
        ([operand], [], []) => Ok(operand),
        _ => Err(TypeError::BadCall {
            func: name.to_string(),
            reason: "expected exactly one positional argument".to_string(),
        }),
    }
}
