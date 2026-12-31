//! The `pop` and `index` `__mlir_op` expressions: upstream's elementwise
//! ops over `!kgen.simd` storage, its `pop.select` of one of two
//! register-passable values, its `pop.simd` lane ops, its `index` ops,
//! its `pop.cast_from_builtin` and `pop.cast_to_builtin` casts between a
//! builtin and its `!kgen.scalar` storage, and its `pop.dtype.to_ui8` and
//! `pop.dtype.from_ui8` between a `!kgen.dtype` and its code, typed as their MLIR verifiers type
//! them, with the `pred`, `fastmathFlags`, and `_type` attributes they
//! take. The admitted set is `mojito_dialect::mlir::MlirOp`, beside
//! `pop.simd.shuffle`, whose `mask` attribute is a lane list rather than a
//! payload-free op.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::param::domain::{known_dtype, known_width};
use mojito_dialect::kgen::param::operator::infix;
use mojito_dialect::kgen::types::{DeferredType, SimdDtypeSlot, SimdType, SimdWidthSlot};
use mojito_dialect::mlir::{
    LaneKinds, MlirLowering, MlirOp, MlirOpError, is_fastmath_attribute, storage_bits,
};
use mojito_dialect::mojito::IndexType;
use mojito_dialect::pop::simd::known_mask;
use mojito_dialect::pop::types::{ArraySizeSlot, ArrayType};
use mojito_dialect::types::PayloadDtype;

impl Checker<'_> {
    /// Type `__mlir_op.`name`[attributes](operands)` for an admitted `pop`
    /// or `index` op, recording it as `MlirOpKind::Pop` with its
    /// `fastmathFlags` attribute, which only the five ops
    /// [`MlirOp::takes_fastmath_flags`] names take. A `pop`
    /// op takes `!kgen.simd` storage operands of one type
    /// ([`SimdType`], never the `SIMD` value holding it), an `index`
    /// op `__mlir_type.index` ones. Arithmetic keeps the operand type,
    /// `pop.cmp` gives the `bool` mask storage of the operand width,
    /// `index.cmp` an `i1`, and
    /// `pop.cast`, `pop.bitcast`, and `pop.simd.splat` the type their
    /// `_type` attribute names. `pop.select` is typed by [`Self::select_result`], the lane ops by
    /// [`Self::lane_op_result`], the casts between `index` or `i1` and its
    /// storage by [`Self::builtin_cast_result`].
    pub(super) fn infer_pop_op(
        &self,
        span: &SourceSpan,
        name: &str,
        call: MethodCallArguments<'_>,
    ) -> Result<AstType, TypeError> {
        let MethodCallArguments {
            param_args,
            args,
            kwargs,
            ..
        } = call;
        let invalid = |reason: String| TypeError::BadCall {
            func: name.to_string(),
            reason,
        };
        if !kwargs.is_empty() {
            return Err(invalid("op operands are positional".to_string()));
        }
        let mut predicate = None;
        let mut result_type = None;
        let mut fastmath = None;
        let mut exact = false;
        for argument in param_args {
            let mojito_ast::ast::ParamArg::Named {
                name: attribute,
                value,
            } = argument
            else {
                return Err(invalid("op attributes are named".to_string()));
            };
            match attribute.as_str() {
                "pred" => {
                    predicate = Some(mlir_attribute(value).ok_or_else(|| {
                        invalid("attribute 'pred' takes an '__mlir_attr' predicate".to_string())
                    })?);
                }
                "_type" => result_type = Some(value.as_ref()),
                "fastmathFlags" => fastmath = Some(value.as_ref()),
                "isExact" => {
                    if mlir_attribute(value) != Some("unit") {
                        return Err(invalid(
                            "attribute 'isExact' takes '__mlir_attr.`unit`'".to_string(),
                        ));
                    }
                    exact = true;
                }
                _ => {
                    return Err(invalid(format!(
                        "attribute '{attribute}' is not an inherent attribute of '{name}'"
                    )));
                }
            }
        }
        let op = MlirOp::parse(name, predicate).map_err(|error| match error {
            MlirOpError::Unknown => TypeError::Unsupported(format!(
                "'__mlir_op.`{name}`' is outside the subset: Mojito admits the `pop` and \
                 `index` ops of upstream's `SIMD`, `SIMDLength`, and `Bool` arithmetic"
            )),
            MlirOpError::MissingPredicate => invalid("op requires attribute 'pred'".to_string()),
            MlirOpError::UnexpectedPredicate => invalid(format!(
                "attribute 'pred' is not an inherent attribute of '{name}'"
            )),
            MlirOpError::BadPredicate(attribute) => invalid(format!(
                "'{attribute}' is not a predicate Mojito admits here"
            )),
        })?;
        let fastmath = match fastmath {
            Some(_) if !op.takes_fastmath_flags() => {
                return Err(invalid(format!(
                    "attribute 'fastmathFlags' is not an inherent attribute of '{name}'"
                )));
            }
            Some(value) => Some(self.fastmath_flags(name, value)?),
            None => None,
        };
        if exact && !op.takes_exact_flag() {
            return Err(invalid(format!(
                "attribute 'isExact' is not an inherent attribute of '{name}'"
            )));
        }
        if args.len() != op.arity() {
            return Err(invalid(format!(
                "op takes {} operand(s), got {}",
                op.arity(),
                args.len()
            )));
        }
        let result_type = match (op.takes_result_type(), result_type) {
            (true, Some(value)) => Some(self.mlir_result_type(value)?),
            (true, None) => return Err(invalid("op requires attribute '_type'".to_string())),
            (false, Some(_)) => {
                return Err(invalid(format!(
                    "attribute '_type' is not an inherent attribute of '{name}'"
                )));
            }
            (false, None) => None,
        };
        let operands = args
            .iter()
            .map(|argument| self.infer(argument))
            .collect::<Result<Vec<_>, _>>()?;
        let subset_error = |error| match error {
            PopTypeError::Verifier(reason) => invalid(reason),
            PopTypeError::Subset(reason) => TypeError::Unsupported(format!("'{name}' {reason}")),
        };
        let result = if op == MlirOp::PopSelect {
            self.select_result(&operands).map_err(subset_error)?
        } else if op.is_builtin_cast() {
            let result_type = result_type.expect("a builtin cast names its result type");
            self.builtin_cast_result(op, &operands, result_type)
                .map_err(subset_error)?
        } else if op.is_dtype_code() {
            self.dtype_code_result(op, &operands).map_err(invalid)?
        } else if op.is_index() {
            self.index_op_result(op, &operands).map_err(invalid)?
        } else if op.is_lane() {
            self.lane_op_result(op, &operands).map_err(invalid)?
        } else {
            self.pop_op_result(op, &operands, result_type)
                .map_err(subset_error)?
        };
        self.record_mlir_op(
            span.clone(),
            mojito_checked::checked::MlirOpKind::Pop {
                op,
                fastmath: fastmath.map(TableParam::from),
            },
        );
        self.record_symbolic_lane_rule(span, name, op, &operands)?;
        Ok(result)
    }

    /// Type ``__mlir_op.`pop.simd.shuffle`[mask=m, _type=T](a, b)`` as
    /// upstream's verifier does: `a` and `b` are `!kgen.simd` storage of
    /// one type, `m` a compile-time `!pop.array<n, index>` of lanes below
    /// twice their width, and `T` storage of their dtype at width `n`. A
    /// width a template leaves open, and a mask it computes from its
    /// parameters, are checked by each instance (`native::mono` closes the
    /// gather). Records `MlirOpKind::SimdShuffle` with the
    /// mask: known, or a template's attribute expression its instance
    /// closes.
    pub(super) fn infer_simd_shuffle_op(
        &self,
        span: &SourceSpan,
        name: &str,
        call: MethodCallArguments<'_>,
    ) -> Result<AstType, TypeError> {
        let MethodCallArguments {
            param_args,
            args,
            kwargs,
            ..
        } = call;
        let invalid = |reason: String| TypeError::BadCall {
            func: name.to_string(),
            reason,
        };
        if !kwargs.is_empty() {
            return Err(invalid("op operands are positional".to_string()));
        }
        let (mut mask, mut result_type) = (None, None);
        for argument in param_args {
            let mojito_ast::ast::ParamArg::Named {
                name: attribute,
                value,
            } = argument
            else {
                return Err(invalid("op attributes are named".to_string()));
            };
            match attribute.as_str() {
                "mask" => mask = Some(value.as_ref()),
                "_type" => result_type = Some(value.as_ref()),
                _ => {
                    return Err(invalid(format!(
                        "attribute '{attribute}' is not an inherent attribute of '{name}'"
                    )));
                }
            }
        }
        let Some(mask) = mask else {
            return Err(invalid("op requires attribute 'mask'".to_string()));
        };
        let Some(result_type) = result_type else {
            return Err(invalid(format!(
                "unable to infer result type from MLIR operation '{name}'"
            )));
        };
        let ShuffleMask { mask, lanes, count } = self.shuffle_mask(name, mask)?;
        if args.len() != 2 {
            return Err(invalid(format!(
                "op expected 2 operands, but found {}",
                args.len()
            )));
        }
        let operands = args
            .iter()
            .map(|argument| self.infer(argument))
            .collect::<Result<Vec<_>, _>>()?;
        let result = self.mlir_result_type(result_type)?;
        self.shuffle_result(&operands, result, &lanes.unwrap_or_default(), count)
            .map_err(invalid)?;
        self.record_mlir_op(
            span.clone(),
            mojito_checked::checked::MlirOpKind::SimdShuffle { mask: mask.into() },
        );
        Ok(result)
    }

    /// `pop.simd.shuffle`'s `mask` attribute, its lanes when it is closed, and
    /// its element count, when its type names one. The verifier reads the attribute's type, as the
    /// pin's does: a closed type is a compile-time `!pop.array<n, index>`
    /// (a `#pop.array` attribute, or a constant holding one), and an open
    /// one (`Array[SIMDLength, n]`'s storage) the instance lowers. A
    /// constant's lanes are the mask; any other attribute is a template's,
    /// which each instance closes and verifies.
    fn shuffle_mask(
        &self,
        name: &str,
        mask: &mojito_ast::ast::ParamArg,
    ) -> Result<ShuffleMask, TypeError> {
        let not_indices = || TypeError::BadCall {
            func: name.to_string(),
            reason: "op expected mask to be a list of indices".to_string(),
        };
        let mojito_ast::ast::ParamArg::Value(expression) = mask else {
            return Err(not_indices());
        };
        let built = {
            let _lifting = self.lifting_position();
            self.compile_dependent_ct_expr(expression)?
        };
        let Some((size, element)) = self.value_type(built).and_then(|ty| {
            let array = ty.dyn_cast::<ArrayType>(self.ctx)?;
            Some((array.size.clone(), AstType(array.element)))
        }) else {
            return Err(not_indices());
        };
        let count = match size {
            ArraySizeSlot::Known(size) => usize::try_from(size).ok(),
            ArraySizeSlot::Expr(_) => None,
        };
        if count.is_some() && !element.is_symbolic(self.ctx) && !element.isa::<IndexType>(self.ctx)
        {
            return Err(not_indices());
        }
        let lanes = (built.is_constant(self.ctx))
            .then(|| built.mask_lanes(self.ctx).ok_or_else(not_indices))
            .transpose()?;
        let mask = lanes
            .as_deref()
            .map_or(built, |lanes| known_mask(self.ctx, lanes));
        Ok(ShuffleMask { mask, lanes, count })
    }

    /// A lane rule over a dtype still a parameter (`pop.mul` in `SIMD`'s
    /// `__mul__`) is the op verifier's in each instance: record it at
    /// `span` as an assertion that the dtype is none the rule excludes.
    fn record_symbolic_lane_rule(
        &self,
        span: &SourceSpan,
        name: &str,
        op: MlirOp,
        operands: &[AstType],
    ) -> Result<(), TypeError> {
        if self.comptime_positions.get() != 0
            || op == MlirOp::PopSelect
            || op.is_builtin_cast()
            || op.is_dtype_code()
            || op.is_index()
            || op.is_lane()
        {
            return Ok(());
        }
        let slots = (operands.first())
            .and_then(|operand| operand.storage_slots(self.ctx))
            .filter(|slots| known_dtype(self.ctx, slots).is_none());
        let (Some(lanes), Some(SimdDtypeSlot::Expr(dtype))) =
            (op.lanes(), slots.map(|slots| slots.dtype))
        else {
            return Ok(());
        };
        // The conjunction of the dtype's `!=` with each dtype the rule
        // excludes, as a `Bool` parameter value.
        let value = Dtype::ALL
            .into_iter()
            .filter(|excluded| !lanes.admits(*excluded))
            .map(|excluded| {
                let excluded = self.dtype_key(excluded)?;
                infix(self.ctx, InfixOp::Ne, dtype, excluded).map_err(param_error)
            })
            .reduce(|left, right| infix(self.ctx, InfixOp::And, left?, right?).map_err(param_error))
            .transpose()?;
        if let Some(value) = value {
            let message =
                mojito_dialect::display::operand_verification_message(name, lanes.describe());
            self.record_instance_constraint(span, value, &message);
        }
        Ok(())
    }

    /// The type a `_type` attribute names: a type annotation, or an
    /// expression denoting one (`Lanes[target, Self.length]._mlir_type`).
    pub(in crate::checker) fn mlir_result_type(
        &self,
        value: &mojito_ast::ast::ParamArg,
    ) -> Result<AstType, TypeError> {
        match value {
            mojito_ast::ast::ParamArg::Value(expression) => {
                self.denoted_type(expression, "attribute '_type'")
            }
            mojito_ast::ast::ParamArg::Named { value, .. } => self.mlir_result_type(value),
        }
    }

    /// Check the `fastmathFlags` attribute: a compile-time `!kgen.deferred`
    /// value, an untyped `#pop.fmf<flag>` attribute or a computation of one
    /// (`flag._mlir_attr()`), returned as its parameter expression. A
    /// closed attribute must be a fast-math flag; a computed one is taken
    /// by its type, as the pin takes it, and each instance closes it.
    fn fastmath_flags(
        &self,
        name: &str,
        value: &mojito_ast::ast::ParamArg,
    ) -> Result<ParamKey, TypeError> {
        let invalid = |reason: String| TypeError::BadCall {
            func: name.to_string(),
            reason,
        };
        let rejected =
            || invalid("attribute 'fastmathFlags' takes a '#pop.fmf<flag>' attribute".to_string());
        let mojito_ast::ast::ParamArg::Value(expression) = value else {
            return Err(rejected());
        };
        let built = {
            let _lifting = self.lifting_position();
            self.compile_dependent_ct_expr(expression)?
        };
        if !self.is_value_of::<DeferredType>(built) {
            return Err(rejected());
        }
        match self.constant(built) {
            Some(PayloadValue::MlirAttr(attribute)) if !is_fastmath_attribute(attribute) => {
                Err(invalid(format!(
                    "Invalid attribute `fastmathFlags` in property conversion: {attribute}"
                )))
            }
            _ => Ok(built),
        }
    }

    /// Check operand `position` of a `pop` op that takes an element index, as
    /// upstream's verifier does: `pop.array.gep`, `pop.simd.extractelement`,
    /// and `pop.simd.insertelement` take an `Int`'s `!kgen.scalar<index>`
    /// storage (`i._mlir_value`), not the builtin `index` that
    /// `i.__mlir_index__()` gives.
    pub(super) fn index_scalar_operand(
        &self,
        position: usize,
        operand: AstType,
    ) -> Result<(), String> {
        operand
            .is_equal_canon(self.ctx, AstType::scalar_storage(self.ctx, Dtype::Int))
            .then_some(())
            .ok_or_else(|| {
                format!(
                    "op operand #{position} must be !kgen.scalar<index>, but got '{}'",
                    self.mlir_spelling(operand)
                )
            })
    }

    /// How an MLIR verifier spells `ty`: the builtins `index` and `i1` bare,
    /// and a `!kgen.simd` storage type unwrapped from its `__mlir_type`
    /// spelling.
    fn mlir_spelling(&self, ty: AstType) -> String {
        let spelled = ty.display(self.printer()).to_string();
        let bare = matches!(
            spelled.as_str(),
            "__mlir_type.index"
                | "__mlir_type.i1"
                | "__mlir_type.ui8"
                | "__mlir_type.`!kgen.dtype`"
        );
        if !bare && ty.storage_slots(self.ctx).is_none() {
            return spelled;
        }
        spelled
            .trim_start_matches("__mlir_type.")
            .trim_matches('`')
            .to_string()
    }

    /// The result of `pop.dtype.to_ui8` (a `!kgen.dtype` to its `ui8` code)
    /// or `pop.dtype.from_ui8` (a code to its `!kgen.dtype`), as upstream's
    /// verifier types them.
    fn dtype_code_result(&self, op: MlirOp, operands: &[AstType]) -> Result<AstType, String> {
        let (dtype, code) = (AstType::kgen_dtype(self.ctx), AstType::ui8(self.ctx));
        let (operand, described, result) = if op == MlirOp::PopDtypeToUi8 {
            (dtype, "8-bit integer DType type", code)
        } else {
            (code, "8-bit unsigned integer", dtype)
        };
        if !operands[0].is_equal_canon(self.ctx, operand) {
            return Err(format!(
                "op operand #0 must be {described}, but got '{}'",
                self.mlir_spelling(operands[0])
            ));
        }
        Ok(result)
    }

    /// The result of an `index` op: every operand is an `index`; the compare
    /// gives an `i1`, the rest an `index`.
    fn index_op_result(&self, op: MlirOp, operands: &[AstType]) -> Result<AstType, String> {
        if let Some((position, found)) = operands
            .iter()
            .enumerate()
            .find(|(_, operand)| !operand.isa::<IndexType>(self.ctx))
        {
            return Err(format!(
                "op operand #{position} must be index, but got '{}'",
                self.mlir_spelling(*found)
            ));
        }
        Ok(if matches!(op, MlirOp::IndexCmp(_)) {
            AstType::i1(self.ctx)
        } else {
            AstType::index(self.ctx)
        })
    }

    /// Check `pop.simd.shuffle` of `operands` by the lanes `mask` (empty while
    /// open) of `count` elements (when its type names them) into `result`, as
    /// upstream's verifier does; a width still a parameter is the instance's
    /// to check.
    fn shuffle_result(
        &self,
        operands: &[AstType],
        result: AstType,
        mask: &[usize],
        count: Option<usize>,
    ) -> Result<(), String> {
        let ctx = self.ctx;
        let slots = |position: &str, ty: AstType| {
            ty.storage_slots(ctx).ok_or_else(|| {
                format!(
                    "op {position} must be parameterized SIMD vector type, but got '{}'",
                    self.mlir_spelling(ty)
                )
            })
        };
        let vector = slots("operand #0", operands[0])?;
        slots("operand #1", operands[1])?;
        if !operands[0].is_equal_canon(ctx, operands[1]) {
            return Err("op failed to verify that all of {lhs, rhs} have same type".to_string());
        }
        let gathered = slots("result #0", result)?;
        if !same_lane(ctx, &gathered, &vector) {
            return Err("op expected result dtype to match operand dtypes".to_string());
        }
        if let Some(count) = count
            && known_width(ctx, &gathered)
                .is_some_and(|lanes| usize::try_from(lanes).ok() != Some(count))
        {
            return Err(format!(
                "op expected result to be a vector of {count} elements"
            ));
        }
        let bound = known_width(ctx, &vector)
            .and_then(|width| usize::try_from(width).ok())
            .map(|width| 2 * width);
        match mask
            .iter()
            .find(|lane| bound.is_some_and(|bound| **lane >= bound))
        {
            Some(lane) => Err(format!("op mask element {lane} is out of bounds")),
            None => Ok(()),
        }
    }

    /// The result of `pop.select`, as upstream's verifier types it: a
    /// `!kgen.scalar<bool>` condition (a `Bool`'s `__mlir_bool__()`) and two
    /// cases of one type, which the result has. Mojito selects trivially
    /// register-passable values, and no literal: the pin types each literal
    /// value apart, so `1` and `2` are cases of two types.
    fn select_result(&self, operands: &[AstType]) -> Result<AstType, PopTypeError> {
        let (condition, case) = (operands[0], operands[1]);
        if !condition.is_equal_canon(self.ctx, AstType::scalar_storage(self.ctx, Dtype::Bool)) {
            return Err(PopTypeError::Verifier(format!(
                "op operand #0 must be !kgen.scalar<bool>, but got '{}'",
                self.mlir_spelling(condition)
            )));
        }
        if !case.is_equal_canon(self.ctx, operands[2]) {
            return Err(PopTypeError::Verifier(
                "op failed to verify that all of {trueValue, falseValue, result} have same type"
                    .to_string(),
            ));
        }
        if case.is_numeric_literal(self.ctx) {
            return Err(PopTypeError::Subset(
                "over literal cases is outside the subset: the pin types each literal value apart"
                    .to_string(),
            ));
        }
        if !self.is_trivial_register_passable(case) {
            return Err(PopTypeError::Subset(format!(
                "over '{case}' is outside the subset: Mojito selects trivially register-passable \
                 values",
                case = case.display(self.printer())
            )));
        }
        Ok(case)
    }

    /// The result of `pop.cast_from_builtin` (a builtin `index`, `i1`, or
    /// `ui8` to the `_type` storage `!kgen.scalar<index>`, `!kgen.scalar<bool>`,
    /// or `!kgen.scalar<ui8>`, an `Int`'s, a `Bool`'s, or a `UInt8`'s) or `pop.cast_to_builtin` (that storage to the
    /// `_type` builtin), as upstream's verifier types them. The pin's other
    /// builtin pairs are outside the subset.
    fn builtin_cast_result(
        &self,
        op: MlirOp,
        operands: &[AstType],
        target: AstType,
    ) -> Result<AstType, PopTypeError> {
        let (ctx, operand) = (self.ctx, operands[0]);
        let outside = || {
            PopTypeError::Subset(format!(
                "from '{}' to '{}' is outside the subset: Mojito admits the casts between \
                 'index' and '!kgen.scalar<index>', 'i1' and '!kgen.scalar<bool>', and 'ui8' \
                 and '!kgen.scalar<ui8>'",
                self.mlir_spelling(operand),
                self.mlir_spelling(target)
            ))
        };
        let pairs = [
            (AstType::index(ctx), Dtype::Int),
            (AstType::i1(ctx), Dtype::Bool),
            (AstType::ui8(ctx), Dtype::UInt8),
        ]
        .map(|(builtin, dtype)| (builtin, dtype, AstType::scalar_storage(ctx, dtype)));
        if op == MlirOp::PopCastFromBuiltin {
            let Some((builtin, dtype, _)) = pairs
                .iter()
                .find(|(_, _, storage)| storage.is_equal_canon(ctx, target))
            else {
                return Err(outside());
            };
            if !operand.is_equal_canon(ctx, *builtin) {
                return Err(PopTypeError::Verifier(format!(
                    "op cannot convert to scalar dtype {} from '{}'",
                    dtype.kgen_mnemonic(),
                    self.mlir_spelling(operand)
                )));
            }
        } else {
            if operand.storage_slots(ctx).is_none() {
                return Err(PopTypeError::Verifier(format!(
                    "op operand #0 must be parameterized SIMD vector type, but got '{}'",
                    self.mlir_spelling(operand)
                )));
            }
            if !pairs.iter().any(|(builtin, _, storage)| {
                builtin.is_equal_canon(ctx, target) && storage.is_equal_canon(ctx, operand)
            }) {
                return Err(outside());
            }
        }
        Ok(target)
    }

    /// The result of a `pop.simd` lane op, as upstream's verifier types it:
    /// `select` takes a `bool` mask and two cases of one vector type at the
    /// mask's width and gives that type; `extractelement` takes a vector and a
    /// `!kgen.scalar<index>` and gives the lane, a width-one vector of its dtype
    /// (`!kgen.scalar<dt>`); `insertelement` takes a vector, a lane of its
    /// dtype, and a `!kgen.scalar<index>` and gives the vector's type; and `reduce_and` and
    /// `reduce_or` take integer or `bool` lanes and give one lane of them.
    fn lane_op_result(&self, op: MlirOp, operands: &[AstType]) -> Result<AstType, String> {
        let ctx = self.ctx;
        let vector = |position: usize| {
            operands[position].storage_slots(ctx).ok_or_else(|| {
                format!(
                    "op operand #{position} must be SIMD type, but got '{}'",
                    self.mlir_spelling(operands[position])
                )
            })
        };
        let index = |position: usize| self.index_scalar_operand(position, operands[position]);
        match op.lowering() {
            MlirLowering::SimdSelect => {
                let mask = vector(0)?;
                if known_dtype(ctx, &mask) != Some(Dtype::Bool) {
                    return Err(format!(
                        "op operand #0 must be !kgen.simd<N, bool>, but got '{}'",
                        self.mlir_spelling(operands[0])
                    ));
                }
                let case = vector(1)?;
                vector(2)?;
                if !operands[1].is_equal_canon(ctx, operands[2]) {
                    return Err(
                        "op failed to verify that all of {trueValue, falseValue, result} have same \
                         type"
                            .to_string(),
                    );
                }
                if !same_width(ctx, &case, &mask) {
                    return Err(format!(
                        "op mask '{}' and cases '{}' differ in width",
                        self.mlir_spelling(operands[0]),
                        self.mlir_spelling(operands[1])
                    ));
                }
                Ok(operands[1])
            }
            MlirLowering::Extract => {
                let held = vector(0)?;
                index(1)?;
                Ok(lane(ctx, &held))
            }
            MlirLowering::Insert => {
                let held = vector(0)?;
                vector(1)?;
                if !operands[1].is_equal_canon(ctx, lane(ctx, &held)) {
                    return Err(
                        "op failed to verify that value type matches dtype of the vector operand"
                            .to_string(),
                    );
                }
                index(2)?;
                Ok(operands[0])
            }
            MlirLowering::Reduce(_) => {
                let held = vector(0)?;
                if known_dtype(ctx, &held)
                    .is_some_and(|dtype| !LaneKinds::IntegralOrBool.admits(dtype))
                {
                    return Err(format!(
                        "op operand #0 must be SIMD type whose element type is {} dtype, but got '{}'",
                        LaneKinds::IntegralOrBool.describe(),
                        self.mlir_spelling(operands[0])
                    ));
                }
                Ok(lane(ctx, &held))
            }
            _ => unreachable!("`{}` is a lane op", op.name()),
        }
    }

    /// The result of a `pop` op over `operands`, with the `_type` attribute's
    /// type when the op takes one.
    fn pop_op_result(
        &self,
        op: MlirOp,
        operands: &[AstType],
        result_type: Option<AstType>,
    ) -> Result<AstType, PopTypeError> {
        let ctx = self.ctx;
        if let Some((position, operand)) = operands
            .iter()
            .enumerate()
            .find(|(_, operand)| operand.storage_slots(ctx).is_none())
        {
            return Err(PopTypeError::Verifier(format!(
                "op operand #{position} must be SIMD type, but got '{}'",
                self.mlir_spelling(*operand)
            )));
        }
        let Some((first, held)) = operands
            .first()
            .and_then(|operand| Some((*operand, operand.storage_slots(ctx)?)))
        else {
            return Err(PopTypeError::Verifier("op takes an operand".to_string()));
        };
        if let Some(other) = operands
            .iter()
            .find(|operand| !operand.is_equal_canon(ctx, first))
        {
            return Err(PopTypeError::Verifier(format!(
                "op requires the same type for all operands and results, found '{}' and '{}'",
                self.mlir_spelling(first),
                self.mlir_spelling(*other)
            )));
        }
        if let Some(lanes) = op.lanes()
            && let Some(dtype) = known_dtype(ctx, &held)
            && !lanes.admits(dtype)
        {
            return Err(if lanes == LaneKinds::IntegralOrBool && dtype.is_float() {
                PopTypeError::Subset(
                    "over float lanes is outside the subset: the pin's LLVM translation rejects \
                     bitwise logic over float lanes"
                        .to_string(),
                )
            } else {
                PopTypeError::Verifier(format!(
                    "op operand #0 must be SIMD type whose element type is {} dtype, but got '{}'",
                    lanes.describe(),
                    self.mlir_spelling(first)
                ))
            });
        }
        let vector = |target: AstType| {
            target.storage_slots(ctx).ok_or_else(|| {
                PopTypeError::Verifier(format!(
                    "op result must be SIMD type, but got '{}'",
                    self.mlir_spelling(target)
                ))
            })
        };
        match op.lowering() {
            MlirLowering::Binary(_) if matches!(op, MlirOp::PopCmp(_)) => Ok(AstType::lanes(
                ctx,
                held.width,
                SimdDtypeSlot::Known(PayloadDtype(Dtype::Bool)),
            )),
            MlirLowering::Cast => {
                let target = result_type.expect("a cast names its result type");
                if !same_width(ctx, &vector(target)?, &held) {
                    return Err(PopTypeError::Verifier(format!(
                        "op operand type '{}' and result type '{}' are cast incompatible",
                        self.mlir_spelling(first),
                        self.mlir_spelling(target)
                    )));
                }
                Ok(target)
            }
            MlirLowering::Bitcast => {
                let target = result_type.expect("a bitcast names its result type");
                // A side still symbolic is the elaborator's per instance.
                let bits = |vector: &SimdType| {
                    Some(storage_bits(
                        known_dtype(ctx, vector)?,
                        known_width(ctx, vector)?,
                    ))
                };
                if let (Some(from), Some(to)) = (bits(&held), bits(&vector(target)?))
                    && from != to
                {
                    return Err(PopTypeError::Verifier(format!(
                        "op input type '{}' and result type '{}' are cast incompatible",
                        self.mlir_spelling(first),
                        self.mlir_spelling(target)
                    )));
                }
                Ok(target)
            }
            MlirLowering::Splat => {
                let target = result_type.expect("a splat names its result type");
                let splats = target
                    .storage_slots(ctx)
                    .is_some_and(|target| lane(ctx, &target).is_equal_canon(ctx, first));
                if splats {
                    return Ok(target);
                }
                Err(PopTypeError::Verifier(format!(
                    "op splats a scalar of the result's element type, but got '{}' for '{}'",
                    self.mlir_spelling(first),
                    self.mlir_spelling(target)
                )))
            }
            _ => Ok(first),
        }
    }
}

/// The text of an ``__mlir_attr.`#…` `` attribute argument.
pub(in crate::checker) fn mlir_attribute(value: &mojito_ast::ast::ParamArg) -> Option<&str> {
    let mojito_ast::ast::ParamArg::Value(Expr {
        kind: ExprKind::Member { object, field },
        ..
    }) = value
    else {
        return None;
    };
    matches!(&object.kind, ExprKind::Identifier(name) if name == "__mlir_attr")
        .then_some(field.as_str())
}

/// A shuffle's mask as its bracket writes it.
struct ShuffleMask {
    /// The mask's attribute: a known one's lanes, or a template's own
    /// expression.
    mask: ParamKey,
    /// The lanes of a known mask.
    lanes: Option<Vec<usize>>,
    /// How many lanes the mask's type holds, where it says.
    count: Option<usize>,
}

/// Why a `pop` op's operands do not type: upstream's verifier rejects them,
/// or the pin accepts them and Mojito does not compute them.
enum PopTypeError {
    Verifier(String),
    Subset(String),
}

/// One lane of `vector`, `!kgen.scalar` of its dtype.
fn lane(ctx: &Context, vector: &SimdType) -> AstType {
    AstType::lanes(ctx, SimdWidthSlot::Known(1), vector.dtype.clone())
}

/// Whether `left` and `right` hold lanes of one dtype.
fn same_lane(ctx: &Context, left: &SimdType, right: &SimdType) -> bool {
    lane(ctx, left).is_equal_canon(ctx, lane(ctx, right))
}

/// Whether `left` and `right` hold as many lanes.
fn same_width(ctx: &Context, left: &SimdType, right: &SimdType) -> bool {
    let mask = |vector: &SimdType| {
        AstType::lanes(
            ctx,
            vector.width.clone(),
            SimdDtypeSlot::Known(PayloadDtype(Dtype::Bool)),
        )
    };
    mask(left).is_equal_canon(ctx, mask(right))
}
