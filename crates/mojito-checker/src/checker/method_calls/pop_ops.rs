//! The `pop` and `index` `__mlir_op` expressions: upstream's elementwise
//! ops over `!kgen.simd` storage, its `pop.select` of one of two
//! register-passable values, its `pop.simd` lane ops, its `index` ops,
//! its `pop.cast_from_builtin` and `pop.cast_to_builtin` casts between a
//! builtin and its `!kgen.scalar` storage, and its `pop.dtype.to_ui8` and
//! `pop.dtype.from_ui8` between a `!kgen.dtype` and its code, typed as their MLIR verifiers type
//! them, with the `pred`, `fastmathFlags`, and `_type` attributes they
//! take. The admitted set is `mojito_types::mlir::MlirOp`, beside
//! `pop.simd.shuffle`, whose `mask` attribute is a lane list rather than a
//! payload-free op.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::types::DeferredType;
use mojito_dialect::mojito::IndexType;
use mojito_dialect::pop::types::{ArraySizeSlot, ArrayType};
use mojito_types::mlir::{
    LaneKinds, MlirLowering, MlirOp, MlirOpError, is_fastmath_attribute, storage_bits,
};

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
    /// `_type` attribute names. `pop.select` is typed by [`select_result`], the lane ops by
    /// [`lane_op_result`], the casts between `index` or `i1` and its
    /// storage by [`builtin_cast_result`].
    pub(super) fn infer_pop_op(
        &self,
        span: &SourceSpan,
        name: &str,
        call: MethodCallArguments<'_>,
    ) -> Result<Ty, TypeError> {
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
            .map(|argument| self.held_type(self.infer(argument)?))
            .collect::<Result<Vec<_>, _>>()?;
        let subset_error = |error| match error {
            PopTypeError::Verifier(reason) => invalid(reason),
            PopTypeError::Subset(reason) => TypeError::Unsupported(format!("'{name}' {reason}")),
        };
        let result = if op == MlirOp::PopSelect {
            select_result(&operands, |ty| {
                self.is_trivial_register_passable(self.asked(ty))
            })
            .map_err(subset_error)?
        } else if op.is_builtin_cast() {
            let result_type = result_type.expect("a builtin cast names its result type");
            builtin_cast_result(op, &operands, result_type).map_err(subset_error)?
        } else if op.is_dtype_code() {
            dtype_code_result(op, &operands).map_err(invalid)?
        } else if op.is_index() {
            index_op_result(op, &operands).map_err(invalid)?
        } else if op.is_lane() {
            lane_op_result(op, &operands).map_err(invalid)?
        } else {
            pop_op_result(op, &operands, result_type).map_err(subset_error)?
        };
        self.record_mlir_op(
            span.clone(),
            mojito_checked::checked::MlirOpKind::Pop { op, fastmath },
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
    ) -> Result<Ty, TypeError> {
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
        let (mask, count) = self.shuffle_mask(name, mask)?;
        if args.len() != 2 {
            return Err(invalid(format!(
                "op expected 2 operands, but found {}",
                args.len()
            )));
        }
        let operands = args
            .iter()
            .map(|argument| self.held_type(self.infer(argument)?))
            .collect::<Result<Vec<_>, _>>()?;
        let result = self.mlir_result_type(result_type)?;
        shuffle_result(&operands, &result, mask.known().unwrap_or_default(), count)
            .map_err(invalid)?;
        self.record_mlir_op(
            span.clone(),
            mojito_checked::checked::MlirOpKind::SimdShuffle { mask },
        );
        Ok(result)
    }

    /// `pop.simd.shuffle`'s `mask` attribute and its element count, when
    /// its type names one. The verifier reads the attribute's type, as the
    /// pin's does: a closed type is a compile-time `!pop.array<n, index>`
    /// (a `#pop.array` attribute, or a constant holding one), and an open
    /// one (`Array[SIMDLength, n]`'s storage) the instance lowers. A
    /// constant's lanes are the mask; any other attribute is a template's,
    /// which each instance closes and verifies.
    fn shuffle_mask(
        &self,
        name: &str,
        mask: &mojito_ast::ast::ParamArg,
    ) -> Result<(mojito_types::types::LaneMask, Option<usize>), TypeError> {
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
        let Some((size, element)) = self.value_type(&built).and_then(|ty| {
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
        let mask = match built.as_constant() {
            Some(value) => mojito_types::types::LaneMask::Known(
                mojito_types::types::LaneMask::attribute_lanes(value).ok_or_else(not_indices)?,
            ),
            None => mojito_types::types::LaneMask::Attribute(built),
        };
        Ok((mask, count))
    }

    /// A lane rule over a dtype still a parameter (`pop.mul` in `SIMD`'s
    /// `__mul__`) is the op verifier's in each instance: record it at
    /// `span` as an assertion that the dtype is none the rule excludes.
    fn record_symbolic_lane_rule(
        &self,
        span: &SourceSpan,
        name: &str,
        op: MlirOp,
        operands: &[Ty],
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
        let (Some(lanes), Some((SimdDtype::Expr(dtype), _))) =
            (op.lanes(), operands.first().and_then(storage_slots))
        else {
            return Ok(());
        };
        if !SimdDtype::Expr(dtype.clone()).is_symbolic() {
            return Ok(());
        }
        let excluded: Vec<_> = Dtype::ALL
            .into_iter()
            .filter(|excluded| !lanes.admits(*excluded))
            .collect();
        // The conjunction of the dtype's `!=` with each excluded one, as a
        // `Bool` parameter value.
        let context = &self.param_context;
        let value = excluded
            .iter()
            .map(|excluded| {
                context
                    .constant(mojito_types::types::dtype_value(*excluded))
                    .and_then(|excluded| context.infix(InfixOp::Ne, &dtype, &excluded))
            })
            .reduce(|left, right| context.infix(InfixOp::And, &left?, &right?))
            .transpose()
            .map_err(param_error)?;
        if let Some(value) = value {
            self.record_instance_constraint(
                span,
                value,
                &mojito_types::types::operand_verification_message(name, lanes.describe()),
            );
        }
        Ok(())
    }

    /// The type a `_type` attribute names: a type annotation, or an
    /// expression denoting one (`Lanes[target, Self.length]._mlir_type`).
    pub(in crate::checker) fn mlir_result_type(
        &self,
        value: &mojito_ast::ast::ParamArg,
    ) -> Result<Ty, TypeError> {
        match value {
            mojito_ast::ast::ParamArg::Value(expression) => self
                .denoted_type(expression, "attribute '_type'")
                .map(TableType::into_ty),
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
    ) -> Result<ParamExpr, TypeError> {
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
        if !self.is_value_of::<DeferredType>(&built) {
            return Err(rejected());
        }
        match built.as_constant() {
            Some(CtValue::MlirAttr(attribute)) if !is_fastmath_attribute(attribute) => {
                Err(invalid(format!(
                    "Invalid attribute `fastmathFlags` in property conversion: {attribute}"
                )))
            }
            _ => Ok(built),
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

/// Check operand `position` of a `pop` op that takes an element index, as
/// upstream's verifier does: `pop.array.gep`, `pop.simd.extractelement`,
/// and `pop.simd.insertelement` take an `Int`'s `!kgen.scalar<index>`
/// storage (`i._mlir_value`), not the builtin `index` that
/// `i.__mlir_index__()` gives.
pub(super) fn index_scalar_operand(position: usize, operand: &Ty) -> Result<(), String> {
    (*operand == mojito_types::types::kgen_simd_ty(Dtype::Int, 1))
        .then_some(())
        .ok_or_else(|| {
            format!(
                "op operand #{position} must be !kgen.scalar<index>, but got '{}'",
                mlir_spelling(operand)
            )
        })
}

/// Why a `pop` op's operands do not type: upstream's verifier rejects them,
/// or the pin accepts them and Mojito does not compute them.
enum PopTypeError {
    Verifier(String),
    Subset(String),
}

/// How an MLIR verifier spells `ty`: the builtins `index` and `i1` bare,
/// and a `!kgen.simd` storage type unwrapped from its `__mlir_type`
/// spelling.
fn mlir_spelling(ty: &Ty) -> String {
    let spelled = ty.to_string();
    let bare = matches!(
        spelled.as_str(),
        "__mlir_type.index" | "__mlir_type.i1" | "__mlir_type.ui8" | "__mlir_type.`!kgen.dtype`"
    );
    if !bare && storage_slots(ty).is_none() {
        return spelled;
    }
    spelled
        .trim_start_matches("__mlir_type.")
        .trim_matches('`')
        .to_string()
}

/// The slots of a `pop` op's `!kgen.simd` storage operand.
fn storage_slots(ty: &Ty) -> Option<(SimdDtype, SimdWidth)> {
    mojito_types::types::kgen_simd_slots(ty.kind())
}

/// The `!kgen.simd` storage of `dtype` lanes at `width`.
fn storage_of(dtype: SimdDtype, width: SimdWidth) -> Result<Ty, String> {
    simd_of(dtype, width)
        .map(|vector| mojito_types::types::simd_storage(&vector).unwrap_or(vector))
        .map_err(|error| error.to_string())
}

/// The result of `pop.dtype.to_ui8` (a `!kgen.dtype` to its `ui8` code)
/// or `pop.dtype.from_ui8` (a code to its `!kgen.dtype`), as upstream's
/// verifier types them.
fn dtype_code_result(op: MlirOp, operands: &[Ty]) -> Result<Ty, String> {
    let (operand, described, result) = if op == MlirOp::PopDtypeToUi8 {
        (Ty::kgen_dtype(), "8-bit integer DType type", Ty::ui8())
    } else {
        (Ty::ui8(), "8-bit unsigned integer", Ty::kgen_dtype())
    };
    if operands[0] != operand {
        return Err(format!(
            "op operand #0 must be {described}, but got '{}'",
            mlir_spelling(&operands[0])
        ));
    }
    Ok(result)
}

/// The result of an `index` op: every operand is an `index`; the compare
/// gives an `i1`, the rest an `index`.
fn index_op_result(op: MlirOp, operands: &[Ty]) -> Result<Ty, String> {
    if let Some((position, found)) = operands
        .iter()
        .enumerate()
        .find(|(_, operand)| **operand != Ty::index())
    {
        return Err(format!(
            "op operand #{position} must be index, but got '{}'",
            mlir_spelling(found)
        ));
    }
    Ok(if matches!(op, MlirOp::IndexCmp(_)) {
        Ty::i1()
    } else {
        Ty::index()
    })
}

/// Check `pop.simd.shuffle` of `operands` by the lanes `mask` (empty while
/// open) of `count` elements (when its type names them) into `result`, as
/// upstream's verifier does; a width still a parameter is the instance's
/// to check.
fn shuffle_result(
    operands: &[Ty],
    result: &Ty,
    mask: &[usize],
    count: Option<usize>,
) -> Result<(), String> {
    let slots = |position: &str, ty: &Ty| {
        storage_slots(ty).ok_or_else(|| {
            format!(
                "op {position} must be parameterized SIMD vector type, but got '{}'",
                mlir_spelling(ty)
            )
        })
    };
    let (dtype, width) = slots("operand #0", &operands[0])?;
    slots("operand #1", &operands[1])?;
    if operands[0] != operands[1] {
        return Err("op failed to verify that all of {lhs, rhs} have same type".to_string());
    }
    let (result_dtype, result_width) = slots("result #0", result)?;
    if result_dtype != dtype {
        return Err("op expected result dtype to match operand dtypes".to_string());
    }
    if let Some(count) = count
        && result_width
            .known()
            .is_some_and(|lanes| usize::try_from(lanes).ok() != Some(count))
    {
        return Err(format!(
            "op expected result to be a vector of {count} elements"
        ));
    }
    let bound = width
        .known()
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
fn select_result(
    operands: &[Ty],
    trivially_register_passable: impl Fn(&Ty) -> bool,
) -> Result<Ty, PopTypeError> {
    if operands[0] != mojito_types::types::kgen_simd_ty(Dtype::Bool, 1) {
        return Err(PopTypeError::Verifier(format!(
            "op operand #0 must be !kgen.scalar<bool>, but got '{}'",
            mlir_spelling(&operands[0])
        )));
    }
    let case = &operands[1];
    if *case != operands[2] {
        return Err(PopTypeError::Verifier(
            "op failed to verify that all of {trueValue, falseValue, result} have same type"
                .to_string(),
        ));
    }
    if case.kind().is_numeric_literal() {
        return Err(PopTypeError::Subset(
            "over literal cases is outside the subset: the pin types each literal value apart"
                .to_string(),
        ));
    }
    if !trivially_register_passable(case) {
        return Err(PopTypeError::Subset(format!(
            "over '{case}' is outside the subset: Mojito selects trivially register-passable \
             values"
        )));
    }
    Ok(case.clone())
}

/// The result of `pop.cast_from_builtin` (a builtin `index`, `i1`, or
/// `ui8` to the `_type` storage `!kgen.scalar<index>`, `!kgen.scalar<bool>`,
/// or `!kgen.scalar<ui8>`, an `Int`'s, a `Bool`'s, or a `UInt8`'s) or `pop.cast_to_builtin` (that storage to the
/// `_type` builtin), as upstream's verifier types them. The pin's other
/// builtin pairs are outside the subset.
fn builtin_cast_result(op: MlirOp, operands: &[Ty], target: Ty) -> Result<Ty, PopTypeError> {
    let operand = &operands[0];
    let outside = || {
        PopTypeError::Subset(format!(
            "from '{}' to '{}' is outside the subset: Mojito admits the casts between \
             'index' and '!kgen.scalar<index>', 'i1' and '!kgen.scalar<bool>', and 'ui8' \
             and '!kgen.scalar<ui8>'",
            mlir_spelling(operand),
            mlir_spelling(&target)
        ))
    };
    let pairs = [
        (Ty::index(), Dtype::Int),
        (Ty::i1(), Dtype::Bool),
        (Ty::ui8(), Dtype::UInt8),
    ]
    .map(|(builtin, dtype)| (builtin, dtype, mojito_types::types::kgen_simd_ty(dtype, 1)));
    if op == MlirOp::PopCastFromBuiltin {
        let Some((builtin, dtype, _)) = pairs.iter().find(|(_, _, storage)| *storage == target)
        else {
            return Err(outside());
        };
        if operand != builtin {
            return Err(PopTypeError::Verifier(format!(
                "op cannot convert to scalar dtype {} from '{}'",
                dtype.kgen_mnemonic(),
                mlir_spelling(operand)
            )));
        }
    } else {
        if storage_slots(operand).is_none() {
            return Err(PopTypeError::Verifier(format!(
                "op operand #0 must be parameterized SIMD vector type, but got '{}'",
                mlir_spelling(operand)
            )));
        }
        if !pairs
            .iter()
            .any(|(builtin, _, storage)| *builtin == target && storage == operand)
        {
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
fn lane_op_result(op: MlirOp, operands: &[Ty]) -> Result<Ty, String> {
    let vector = |position: usize| {
        storage_slots(&operands[position]).ok_or_else(|| {
            format!(
                "op operand #{position} must be SIMD type, but got '{}'",
                mlir_spelling(&operands[position])
            )
        })
    };
    let index = |position: usize| index_scalar_operand(position, &operands[position]);
    let lane = |dtype: SimdDtype| storage_of(dtype, SimdWidth::Known(1));
    match op.lowering() {
        MlirLowering::SimdSelect => {
            let (mask, width) = vector(0)?;
            if mask.known() != Some(Dtype::Bool) {
                return Err(format!(
                    "op operand #0 must be !kgen.simd<N, bool>, but got '{}'",
                    mlir_spelling(&operands[0])
                ));
            }
            let (_, case_width) = vector(1)?;
            vector(2)?;
            if operands[1] != operands[2] {
                return Err(
                    "op failed to verify that all of {trueValue, falseValue, result} have same \
                     type"
                        .to_string(),
                );
            }
            if case_width != width {
                return Err(format!(
                    "op mask '{}' and cases '{}' differ in width",
                    mlir_spelling(&operands[0]),
                    mlir_spelling(&operands[1])
                ));
            }
            Ok(operands[1].clone())
        }
        MlirLowering::Extract => {
            let (dtype, _) = vector(0)?;
            index(1)?;
            lane(dtype)
        }
        MlirLowering::Insert => {
            let (dtype, _) = vector(0)?;
            if vector(1)? != (dtype, SimdWidth::Known(1)) {
                return Err(
                    "op failed to verify that value type matches dtype of the vector operand"
                        .to_string(),
                );
            }
            index(2)?;
            Ok(operands[0].clone())
        }
        MlirLowering::Reduce(_) => {
            let (dtype, _) = vector(0)?;
            if !dtype.licenses(|dtype| LaneKinds::IntegralOrBool.admits(dtype)) {
                return Err(format!(
                    "op operand #0 must be SIMD type whose element type is {} dtype, but got '{}'",
                    LaneKinds::IntegralOrBool.describe(),
                    mlir_spelling(&operands[0])
                ));
            }
            lane(dtype)
        }
        _ => unreachable!("`{}` is a lane op", op.name()),
    }
}

/// The result of a `pop` op over `operands`, with the `_type` attribute's
/// type when the op takes one.
fn pop_op_result(op: MlirOp, operands: &[Ty], result_type: Option<Ty>) -> Result<Ty, PopTypeError> {
    if let Some((position, operand)) = operands
        .iter()
        .enumerate()
        .find(|(_, operand)| storage_slots(operand).is_none())
    {
        return Err(PopTypeError::Verifier(format!(
            "op operand #{position} must be SIMD type, but got '{}'",
            mlir_spelling(operand)
        )));
    }
    let Some((dtype, width)) = operands.first().and_then(storage_slots) else {
        return Err(PopTypeError::Verifier("op takes an operand".to_string()));
    };
    if let Some(other) = operands.iter().find(|operand| **operand != operands[0]) {
        return Err(PopTypeError::Verifier(format!(
            "op requires the same type for all operands and results, found '{}' and '{}'",
            mlir_spelling(&operands[0]),
            mlir_spelling(other)
        )));
    }
    if let Some(lanes) = op.lanes()
        && !dtype.licenses(|dtype| lanes.admits(dtype))
    {
        let floats =
            lanes == LaneKinds::IntegralOrBool && dtype.known().is_some_and(Dtype::is_float);
        return Err(if floats {
            PopTypeError::Subset(
                "over float lanes is outside the subset: the pin's LLVM translation rejects \
                 bitwise logic over float lanes"
                    .to_string(),
            )
        } else {
            PopTypeError::Verifier(format!(
                "op operand #0 must be SIMD type whose element type is {} dtype, but got '{}'",
                lanes.describe(),
                mlir_spelling(&operands[0])
            ))
        });
    }
    match op.lowering() {
        MlirLowering::Binary(_) if matches!(op, MlirOp::PopCmp(_)) => {
            storage_of(SimdDtype::Known(Dtype::Bool), width).map_err(PopTypeError::Verifier)
        }
        MlirLowering::Cast => {
            let target = result_type.expect("a cast names its result type");
            let Some((_, target_width)) = storage_slots(&target) else {
                return Err(PopTypeError::Verifier(format!(
                    "op result must be SIMD type, but got '{}'",
                    mlir_spelling(&target)
                )));
            };
            if target_width != width {
                return Err(PopTypeError::Verifier(format!(
                    "op operand type '{}' and result type '{}' are cast incompatible",
                    mlir_spelling(&operands[0]),
                    mlir_spelling(&target)
                )));
            }
            Ok(target)
        }
        MlirLowering::Bitcast => {
            let target = result_type.expect("a bitcast names its result type");
            let Some((target_dtype, target_width)) = storage_slots(&target) else {
                return Err(PopTypeError::Verifier(format!(
                    "op result must be SIMD type, but got '{}'",
                    mlir_spelling(&target)
                )));
            };
            // A side still symbolic is the elaborator's per instance.
            let bits = |dtype: &SimdDtype, width: &SimdWidth| {
                Some(storage_bits(dtype.known()?, width.known()?))
            };
            if let (Some(from), Some(to)) =
                (bits(&dtype, &width), bits(&target_dtype, &target_width))
                && from != to
            {
                return Err(PopTypeError::Verifier(format!(
                    "op input type '{}' and result type '{}' are cast incompatible",
                    mlir_spelling(&operands[0]),
                    mlir_spelling(&target)
                )));
            }
            Ok(target)
        }
        MlirLowering::Splat => {
            let target = result_type.expect("a splat names its result type");
            match storage_slots(&target) {
                Some((target_dtype, _))
                    if target_dtype == dtype && width == SimdWidth::Known(1) =>
                {
                    Ok(target)
                }
                _ => Err(PopTypeError::Verifier(format!(
                    "op splats a scalar of the result's element type, but got '{}' for '{}'",
                    mlir_spelling(&operands[0]),
                    mlir_spelling(&target)
                ))),
            }
        }
        _ => Ok(operands[0].clone()),
    }
}
