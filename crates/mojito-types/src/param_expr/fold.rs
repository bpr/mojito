//! The one concrete folder for compile-time scalar operators.
//!
//! Every phase that needs the value of `left op right` over two concrete
//! [`CtValue`]s calls [`fold_infix`]: the checker's constant evaluators, the
//! elaborator, native monomorphization, and the canonicalizing
//! [`ParamContext`](super::ParamContext) constructors. Name resolution, lazy
//! branch selection, and CTFE stay with their owners; only operator semantics
//! live here.
//!
//! Arithmetic domains are explicit. Exact literals never narrow. Machine
//! `Int`/`UInt` addition, subtraction, and multiplication wrap at 64 bits, and
//! `//`/`%` floor toward the divisor's sign, as the pinned Mojo folds them
//! (`assets/ok/param_expr_arithmetic.mojo`,
//! `param_expr_overflow.mojo`). A literal beside a machine operand converts
//! to the machine type first.
//!
//! A machine scalar or SIMD lane is the `binary` or `unary` lane its
//! operator dunder's body computes, by the evaluator the VM runs
//! ([`binary_lane`], [`unary_lane`]), with what the dunder adds around the
//! op: an integer `//` or `%` by zero is the zero lane `SIMD.__floordiv__`
//! selects, and a shift outside the lane is refused, as the pin refuses the
//! poison. A literal or a width-1 operand beside a lane splats through
//! [`CtLane::of_int_literal`]/[`CtLane::of_float_literal`], and a
//! comparison is `pop.cmp`, which gives a `bool` mask under its predicates
//! (a NaN lane is unequal to everything, and ordered under no other
//! predicate).

use super::{ParamError, ParamOp};
use crate::ct::{CtLane, CtValue, TargetField, lane_compare};
use crate::mlir::{Lane, binary_lane, unary_lane};
use crate::types::{Ty, TyKind, same_type};
use mojito_ast::ast::{Dtype, InfixOp, PrefixOp};
use mojito_common::literal::{FloatLiteral, IntLiteral};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Fold `left op right` over two concrete values.
///
/// `and`/`or`, membership, and any operator with a lazily evaluated operand
/// belong to the caller; this entry receives operands that are already
/// required.
pub fn fold_infix(op: InfixOp, left: &CtValue, right: &CtValue) -> Result<CtValue, ParamError> {
    use InfixOp::{Eq, Ge, Gt, Le, Lt, Ne};
    match (left, right) {
        // A KGEN string or an untyped attribute implements no operator.
        (CtValue::KgenString(_), _) | (_, CtValue::KgenString(_)) => {
            return Err(unsupported(&format!(
                "'{}' does not implement the '{}' method",
                crate::types::KGEN_STRING_TYPE_SPELLING,
                op.dunder().unwrap_or("operator")
            )));
        }
        (CtValue::MlirAttr(_), _) | (_, CtValue::MlirAttr(_)) => {
            return Err(unsupported(&format!(
                "'{}' does not implement the '{}' method",
                crate::types::KGEN_DEFERRED_TYPE_SPELLING,
                op.dunder().unwrap_or("operator")
            )));
        }
        (CtValue::Type(a), CtValue::Type(b)) => {
            return match op {
                Eq => Ok(CtValue::Bool(same_type(a, b))),
                Ne => Ok(CtValue::Bool(!same_type(a, b))),
                _ => Err(unsupported(
                    "only == and != are defined for compile-time types",
                )),
            };
        }
        (CtValue::Str(a), CtValue::Str(b)) => {
            return match op {
                InfixOp::Add => Ok(CtValue::Str(format!("{a}{b}"))),
                Eq => Ok(CtValue::Bool(a == b)),
                Ne => Ok(CtValue::Bool(a != b)),
                _ => Err(unsupported("unsupported compile-time String operator")),
            };
        }
        (CtValue::Bool(a), CtValue::Bool(b)) => {
            return match op {
                Eq => Ok(CtValue::Bool(a == b)),
                Ne | InfixOp::BitXor => Ok(CtValue::Bool(a != b)),
                InfixOp::And | InfixOp::BitAnd => Ok(CtValue::Bool(*a && *b)),
                InfixOp::Or | InfixOp::BitOr => Ok(CtValue::Bool(*a || *b)),
                _ => Err(unsupported("unsupported compile-time Bool operator")),
            };
        }
        (CtValue::Simd { .. }, _) | (_, CtValue::Simd { .. }) => {
            return fold_lanes(op, left, right);
        }
        // A `#pop<int_literal_bin>`/`#pop<float_literal_bin>` attribute or
        // its `…_cmp` predicate: the exact literal arithmetic, a literal
        // attribute again, or a `Bool`. `int_literal_bin`'s `floordiv` and
        // `mod` by zero are `0`, as the pin folds them.
        (CtValue::PopIntLiteral(_), CtValue::PopIntLiteral(b))
            if matches!(op, InfixOp::FloorDiv | InfixOp::Mod) && b.is_zero() =>
        {
            return Ok(CtValue::PopIntLiteral(IntLiteral::from(0_i64)));
        }
        (CtValue::PopIntLiteral(a), CtValue::PopIntLiteral(b)) => {
            let (a, b) = (
                CtValue::IntLiteral(a.clone()),
                CtValue::IntLiteral(b.clone()),
            );
            return fold_infix(op, &a, &b).map(|value| value.literal_value().unwrap_or(value));
        }
        (CtValue::PopFloatLiteral(a), CtValue::PopFloatLiteral(b)) => {
            let (a, b) = (
                CtValue::FloatLiteral(a.clone()),
                CtValue::FloatLiteral(b.clone()),
            );
            return fold_infix(op, &a, &b).map(|value| value.literal_value().unwrap_or(value));
        }
        _ => {}
    }
    if matches!(op, Eq | Ne | Lt | Gt | Le | Ge) {
        return compare(op, left, right).map(CtValue::Bool);
    }
    let machine = |value: f64| CtValue::Float(value.to_bits());
    match (left, right) {
        (CtValue::Int(a), CtValue::Int(b)) => fold_int(op, *a, *b).map(CtValue::Int),
        (CtValue::UInt(a), CtValue::UInt(b)) => fold_uint(op, *a, *b).map(CtValue::UInt),
        (CtValue::Index(a), CtValue::Index(b)) => fold_int(op, *a, *b).map(CtValue::Index),
        (CtValue::IntLiteral(a), CtValue::IntLiteral(b)) => {
            fold_int_literal(op, a, b).map(|value| match value {
                ExactNumber::Int(value) => CtValue::IntLiteral(value),
                ExactNumber::Float(value) => CtValue::FloatLiteral(value),
            })
        }
        (CtValue::FloatLiteral(a), CtValue::FloatLiteral(b)) => {
            fold_float_literal(op, a, b).map(CtValue::FloatLiteral)
        }
        (CtValue::Float(a), CtValue::Float(b)) => {
            fold_float(op, f64::from_bits(*a), f64::from_bits(*b)).map(machine)
        }
        // A literal beside a machine operand takes the machine type.
        (CtValue::Int(a), CtValue::IntLiteral(b)) => {
            fold_int(op, *a, machine_int(b)?).map(CtValue::Int)
        }
        (CtValue::IntLiteral(a), CtValue::Int(b)) => {
            fold_int(op, machine_int(a)?, *b).map(CtValue::Int)
        }
        (CtValue::UInt(a), CtValue::IntLiteral(b)) => {
            fold_uint(op, *a, machine_uint(b)?).map(CtValue::UInt)
        }
        (CtValue::IntLiteral(a), CtValue::UInt(b)) => {
            fold_uint(op, machine_uint(a)?, *b).map(CtValue::UInt)
        }
        (CtValue::Index(a), CtValue::IntLiteral(b)) => {
            fold_int(op, *a, machine_int(b)?).map(CtValue::Index)
        }
        (CtValue::IntLiteral(a), CtValue::Index(b)) => {
            fold_int(op, machine_int(a)?, *b).map(CtValue::Index)
        }
        (CtValue::FloatLiteral(a), CtValue::IntLiteral(b)) => {
            fold_float_literal(op, a, &FloatLiteral::from_int(b)).map(CtValue::FloatLiteral)
        }
        (CtValue::IntLiteral(a), CtValue::FloatLiteral(b))
            if matches!(
                op,
                InfixOp::Add | InfixOp::Sub | InfixOp::Mul | InfixOp::Div
            ) =>
        {
            fold_float_literal(op, &FloatLiteral::from_int(a), b).map(CtValue::FloatLiteral)
        }
        (CtValue::Float(a), literal @ (CtValue::IntLiteral(_) | CtValue::FloatLiteral(_))) => {
            fold_float(op, f64::from_bits(*a), machine_literal(literal)?).map(machine)
        }
        (literal @ (CtValue::IntLiteral(_) | CtValue::FloatLiteral(_)), CtValue::Float(b)) => {
            fold_float(op, machine_literal(literal)?, f64::from_bits(*b)).map(machine)
        }
        _ => Err(unsupported("unsupported compile-time operands")),
    }
}

/// Fold unary `-` over one concrete value. A `bool` lane negates to its
/// inversion, as the pin folds `pop.neg` over a mask.
pub fn fold_neg(value: &CtValue) -> Result<CtValue, ParamError> {
    match value {
        CtValue::IntLiteral(value) => Ok(CtValue::IntLiteral(value.neg())),
        CtValue::FloatLiteral(value) => Ok(CtValue::FloatLiteral(value.neg())),
        CtValue::Simd { dtype, lanes } => map_lanes(*dtype, lanes, |lane| neg_lane(*dtype, lane))
            .ok_or_else(|| unsupported("unary '-' expects numeric or bool SIMD lanes")),
        CtValue::Int(_) | CtValue::Float(_) => scalar_unary(PrefixOp::Neg, value)
            .ok_or_else(|| unsupported("unary '-' expects a comptime numeric value")),
        _ => Err(unsupported("unary '-' expects a comptime numeric value")),
    }
}

/// Fold unary `~` over one concrete value: an integer's two's-complement
/// inversion, which an exact literal takes as `-value - 1`.
pub fn fold_invert(value: &CtValue) -> Result<CtValue, ParamError> {
    match value {
        CtValue::Index(value) => Ok(CtValue::Index(!value)),
        CtValue::IntLiteral(value) => Ok(CtValue::IntLiteral(
            value.neg().sub(&IntLiteral::from(1i64)),
        )),
        CtValue::Simd { dtype, lanes } => {
            map_lanes(*dtype, lanes, |lane| unary(PrefixOp::Invert, *dtype, lane))
                .ok_or_else(|| unsupported("unary '~' expects integer or bool SIMD lanes"))
        }
        CtValue::Int(_) | CtValue::UInt(_) | CtValue::Bool(_) => {
            scalar_unary(PrefixOp::Invert, value)
                .ok_or_else(|| unsupported("unary '~' expects a comptime integer value"))
        }
        _ => Err(unsupported("unary '~' expects a comptime integer value")),
    }
}

/// Compare two concrete values numerically (`DType` supports `==`/`!=`).
///
/// Numbers compare by exact rational value across kinds, so a literal and a
/// machine operand compare mathematically. A NaN operand has no exact value
/// and is an error rather than an ordering.
pub fn compare(op: InfixOp, left: &CtValue, right: &CtValue) -> Result<bool, ParamError> {
    use InfixOp::{Eq, Ge, Gt, Le, Lt, Ne};
    if let (Some(left), Some(right)) = (
        crate::types::dtype_of_value(left),
        crate::types::dtype_of_value(right),
    ) {
        return match op {
            Eq => Ok(left == right),
            Ne => Ok(left != right),
            _ => Err(unsupported(
                "'DType' supports only '==' and '!=' comparisons",
            )),
        };
    }
    let (Some(exact_left), Some(exact_right)) = (exact(left), exact(right)) else {
        // A NaN or an infinity has no exact value: it compares as
        // `pop.cmp`'s predicates do.
        let float = |value: &CtValue| match value {
            CtValue::Float(bits) => Some(f64::from_bits(*bits)),
            _ => machine_literal(value).ok(),
        };
        return float(left)
            .zip(float(right))
            .and_then(|(left, right)| lane_compare(op, left, right))
            .ok_or_else(|| unsupported("numeric comparison expects numeric operands"));
    };
    let ordering = exact_left.as_rational().cmp(exact_right.as_rational());
    Ok(match op {
        Eq => ordering.is_eq(),
        Ne => !ordering.is_eq(),
        Lt => ordering.is_lt(),
        Gt => ordering.is_gt(),
        Le => !ordering.is_gt(),
        Ge => !ordering.is_lt(),
        _ => return Err(unsupported("unsupported compile-time comparison")),
    })
}

/// Fold the source comparison `left op right`, upstream's folded
/// `SIMD.__eq__`/`__ne__`/`__lt__` family, to a `Bool`.
///
/// [`fold_infix`] is `pop.cmp`, elementwise over SIMD lanes; the dunder
/// reads its mask as a `Bool`: `==` when every lane holds, and an ordered
/// operator when any lane holds, as a folded call drops its `comptime
/// assert` that the operands be scalars. `!=` is `not ==` over every
/// operand kind, so a NaN makes it hold, as `pop.cmp ne` does. Any
/// other operator, and a non-SIMD comparison, folds as [`fold_infix`]
/// folds it.
pub fn fold_comparison(
    op: InfixOp,
    left: &CtValue,
    right: &CtValue,
) -> Result<CtValue, ParamError> {
    use InfixOp::{Eq, Ge, Gt, Le, Lt, Ne};
    if op == Ne
        && let CtValue::Bool(equal) = fold_comparison(Eq, left, right)?
    {
        return Ok(CtValue::Bool(!equal));
    }
    let simd = matches!(left, CtValue::Simd { .. }) || matches!(right, CtValue::Simd { .. });
    if !simd || !matches!(op, Eq | Lt | Gt | Le | Ge) {
        return fold_infix(op, left, right);
    }
    let CtValue::Simd { lanes, .. } = fold_infix(op, left, right)? else {
        return Err(unsupported("a SIMD comparison expects a mask"));
    };
    let mut mask = lanes.iter().map(|lane| match lane {
        CtLane::Bool(value) => Ok(*value),
        _ => Err(unsupported("a SIMD comparison expects a bool mask")),
    });
    Ok(CtValue::Bool(match op {
        Eq => mask.try_fold(true, |all, lane| lane.map(|lane| all && lane))?,
        _ => mask.try_fold(false, |any, lane| lane.map(|lane| any || lane))?,
    }))
}

/// `pop.cmp` over two closed storages: their lanes' `bool` mask.
///
/// The [`ParamOp::SimdCmpEq`] … `SimdCmpLe` lane compare reads the lanes
/// as [`fold_infix`] compares them, so a NaN lane is `ne` to everything, as
/// the pin's compile-time folder answers it.
pub fn fold_lane_compare(
    op: ParamOp,
    left: &CtValue,
    right: &CtValue,
) -> Result<CtValue, ParamError> {
    let infix = match op {
        ParamOp::SimdCmpEq => InfixOp::Eq,
        ParamOp::SimdCmpNe => InfixOp::Ne,
        ParamOp::SimdCmpLt => InfixOp::Lt,
        ParamOp::SimdCmpLe => InfixOp::Le,
        _ => return Err(unsupported(&format!("'{}' is no lane compare", op.name()))),
    };
    let lanes = match fold_infix(infix, left, right)? {
        CtValue::Simd { lanes, .. } => lanes,
        CtValue::Bool(value) => vec![CtLane::Bool(value)],
        _ => return Err(unsupported("a lane compare expects a mask")),
    };
    Ok(CtValue::Simd {
        dtype: Dtype::Bool,
        lanes,
    })
}

/// `pop.simd.reduce_and` or `reduce_or` ([`ParamOp::SimdReduceAnd`],
/// `SimdReduceOr`) over a closed `bool` mask: the `Bool` whether every lane,
/// or some lane, is set.
pub fn fold_mask_reduction(op: ParamOp, mask: &CtValue) -> Result<CtValue, ParamError> {
    let reduction = match op {
        ParamOp::SimdReduceAnd => crate::mlir::SimdReduction::And,
        ParamOp::SimdReduceOr => crate::mlir::SimdReduction::Or,
        _ => {
            return Err(unsupported(&format!(
                "'{}' is no mask reduction",
                op.name()
            )));
        }
    };
    let lanes = match mask {
        CtValue::Bool(value) => vec![*value],
        CtValue::Simd { lanes, .. } => lanes
            .iter()
            .map(|lane| match lane {
                CtLane::Bool(value) => Ok(*value),
                _ => Err(unsupported("a mask reduction expects 'bool' lanes")),
            })
            .collect::<Result<_, _>>()?,
        _ => return Err(unsupported("a mask reduction expects a 'bool' mask")),
    };
    Ok(CtValue::Bool(reduction.reduce_bools(lanes.into_iter())))
}

/// Whether the source comparison `left op right` holds, as
/// [`fold_comparison`] folds it; `None` when the folder refuses the
/// operands.
pub fn comparison_holds(op: InfixOp, left: &CtValue, right: &CtValue) -> Option<bool> {
    match fold_comparison(op, left, right).ok()? {
        CtValue::Bool(value) => Some(value),
        _ => None,
    }
}

/// `pop.cast_to_builtin` over a concrete value.
///
/// An `Int`, or a literal materialized to one first, casts to the `index`
/// it stores, a `Bool` or its `!kgen.scalar<bool>` storage to the `i1` it
/// holds, and a `!kgen.scalar<ui8>` to the `ui8` of the same lane.
pub fn fold_cast_to_builtin(value: &CtValue) -> Result<CtValue, ParamError> {
    match value {
        CtValue::Int(value) => Ok(CtValue::Index(*value)),
        CtValue::Bool(_) => Ok(value.clone()),
        CtValue::Simd {
            dtype: Dtype::UInt8,
            lanes,
        } if lanes.len() == 1 => Ok(value.clone()),
        CtValue::Simd {
            dtype: Dtype::Bool,
            lanes,
        } if let [CtLane::Bool(value)] = lanes.as_slice() => Ok(CtValue::Bool(*value)),
        CtValue::IntLiteral(value) => machine_int(value).map(CtValue::Index),
        _ => Err(unsupported("'__mlir_index__' expects a compile-time 'Int'")),
    }
}

/// `pop.cast_from_builtin` over a concrete value: an `index` as the `Int`
/// whose storage it is, an `i1` as a `Bool`'s `!kgen.scalar<bool>`
/// storage, or a `ui8` as the `!kgen.scalar<ui8>` of the same lane.
pub fn fold_cast_from_builtin(value: &CtValue) -> Result<CtValue, ParamError> {
    match value {
        CtValue::Index(value) => Ok(CtValue::Int(*value)),
        CtValue::Simd {
            dtype: Dtype::UInt8,
            lanes,
        } if lanes.len() == 1 => Ok(value.clone()),
        CtValue::Bool(value) => Ok(CtValue::Simd {
            dtype: Dtype::Bool,
            lanes: vec![CtLane::Bool(*value)],
        }),
        _ => Err(unsupported(&format!(
            "'Int(mlir_value=)' expects a compile-time '{}'",
            crate::types::MLIR_INDEX_TYPE_SPELLING
        ))),
    }
}

/// KGEN's `data_to_str` over concrete operands: the text of the view
/// `string`, then of each view in the list `rest`, as a `!kgen.string`.
pub fn fold_data_to_str(string: &CtValue, rest: &CtValue) -> Result<CtValue, ParamError> {
    let (CtValue::Tuple(rest) | CtValue::List(rest)) = rest else {
        return Err(unsupported("'data_to_str' expects a list of string views"));
    };
    let mut bytes = view_bytes(string)?;
    for view in rest {
        bytes.extend(view_bytes(view)?);
    }
    String::from_utf8(bytes)
        .map(CtValue::KgenString)
        .map_err(|_| unsupported("'data_to_str' reads bytes that are not UTF-8"))
}

/// `#pop.string_concat` over two concrete `!kgen.string`s.
pub fn fold_string_concat(left: &CtValue, right: &CtValue) -> Result<CtValue, ParamError> {
    match (left, right) {
        (CtValue::KgenString(left), CtValue::KgenString(right)) => {
            Ok(CtValue::KgenString(format!("{left}{right}")))
        }
        _ => Err(unsupported(
            "'#pop.string_concat' expects two '!kgen.string' values",
        )),
    }
}

/// KGEN's `target_get_field` over a concrete target and field name.
pub fn fold_target_get_field(target: &CtValue, name: &CtValue) -> Result<CtValue, ParamError> {
    let (target, name) = target_operands("target_get_field", target, name)?;
    target
        .field(name)
        .map(|field| match field {
            TargetField::Text(text) => CtValue::KgenString(text),
            TargetField::Index(value) => CtValue::Index(value),
        })
        .ok_or_else(|| unsupported(&format!("'target_get_field' reads no field '{name}'")))
}

/// KGEN's `target_has_feature` over a concrete target and feature name.
pub fn fold_target_has_feature(target: &CtValue, name: &CtValue) -> Result<CtValue, ParamError> {
    let (target, name) = target_operands("target_has_feature", target, name)?;
    Ok(CtValue::Bool(target.has_feature(name)))
}

/// The compile-time defines of one compilation (`mojo -D name=value`), by
/// name. A `-D name` that gives no value defines `name` as the empty
/// string, as at the pin.
pub type CompileTimeDefines = Arc<BTreeMap<String, String>>;

/// Run `run` with `defines` as the compilation's compile-time defines.
///
/// Every `get_env` fold reads the table ([`compile_time_define`]), and the
/// enclosing table is restored afterwards. The table is per thread: a phase
/// that moves its work to another thread reinstalls
/// [`compile_time_defines`] there.
pub fn with_compile_time_defines<R>(defines: &CompileTimeDefines, run: impl FnOnce() -> R) -> R {
    struct Restore(Option<CompileTimeDefines>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some(enclosing) = self.0.take() {
                DEFINES.with(|table| table.replace(enclosing));
            }
        }
    }
    let _restore = Restore(Some(
        DEFINES.with(|table| table.replace(Arc::clone(defines))),
    ));
    run()
}

/// The compile-time defines installed on this thread.
pub fn compile_time_defines() -> CompileTimeDefines {
    DEFINES.with(|table| Arc::clone(&table.borrow()))
}

/// The value of the compile-time define `name` (`mojo -D name=value`),
/// if it is defined.
pub fn compile_time_define(name: &str) -> Option<String> {
    DEFINES.with(|table| table.borrow().get(name).cloned())
}

/// KGEN's `get_env` over a concrete define name at result type `ty`.
///
/// It is whether the define exists (a `Bool`), or its value as a
/// `!kgen.string` or an `index`, which fails over an undefined name as at
/// the pin.
pub fn fold_get_env(ty: &Ty, name: &CtValue) -> Result<CtValue, ParamError> {
    let CtValue::KgenString(name) = name else {
        return Err(ParamError::TypeMismatch {
            operation: "get_env".to_string(),
            expected: "a '!kgen.string' define name".to_string(),
            found: format!("{name:?}"),
        });
    };
    let value = compile_time_define(name);
    if *ty == Ty::bool() {
        return Ok(CtValue::Bool(value.is_some()));
    }
    let value = value.ok_or_else(|| {
        ParamError::Constraint(format!(
            "define '{name}' does not exist, please provide it via -D"
        ))
    })?;
    match ty.kind() {
        TyKind::KgenString => Ok(CtValue::KgenString(value)),
        TyKind::Index => value
            .parse::<i64>()
            .map(CtValue::Index)
            .map_err(|_| ParamError::Constraint(format!("define '{name}' is not an integer"))),
        _ => Err(ParamError::TypeMismatch {
            operation: "get_env".to_string(),
            expected: "an 'i1', '!kgen.string', or 'index' result".to_string(),
            found: ty.to_string(),
        }),
    }
}

/// `pop.dtype.from_ui8` over a concrete `ui8` code: the dtype it names.
/// A code no `DType` member has is unsupported, since a `!kgen.dtype`
/// value holds a member rather than the byte.
pub fn fold_dtype_from_ui8(code: &CtValue) -> Result<CtValue, ParamError> {
    let lane = match code {
        CtValue::Simd {
            dtype: Dtype::UInt8,
            lanes,
        } => match lanes.as_slice() {
            [CtLane::Int(lane)] => u8::try_from(*lane).ok(),
            _ => None,
        },
        _ => None,
    }
    .ok_or_else(|| unsupported("'pop.dtype.from_ui8' expects a compile-time 'ui8'"))?;
    Dtype::from_code(lane)
        .map(CtValue::Dtype)
        .ok_or_else(|| unsupported(&format!("DType code {lane} is not supported yet")))
}

/// `pop.dtype.to_ui8` over a concrete `!kgen.dtype`: its code, a `ui8`.
pub fn fold_dtype_to_ui8(dtype: &CtValue) -> Result<CtValue, ParamError> {
    match dtype {
        CtValue::Dtype(dtype) => Ok(CtValue::Simd {
            dtype: Dtype::UInt8,
            lanes: vec![CtLane::Int(i128::from(dtype.code()))],
        }),
        _ => Err(unsupported(
            "'pop.dtype.to_ui8' expects a compile-time '!kgen.dtype'",
        )),
    }
}

/// `#pop.int_literal_convert` or `#pop<float_literal_convert>` of a
/// concrete literal at the `!kgen.simd` storage type `ty`.
///
/// The value is the literal in every lane of the vector `ty` stores, held
/// as [`fold_lane_op`] holds a vector.
///
/// An integer lane wraps the integer as the pin does, a float lane rounds
/// the exact value once, and a `bool` lane is whether the integer is
/// nonzero. A float literal converts only into float lanes.
pub fn fold_literal_convert(
    op: ParamOp,
    ty: &crate::types::Ty,
    literal: &CtValue,
) -> Result<CtValue, ParamError> {
    let no_value = || {
        unsupported(&format!(
            "'{}' of '{literal}' at '{ty}' has no compile-time value",
            op.name()
        ))
    };
    let vector_ty = crate::types::storage_value_ty(ty);
    let (dtype, width) = vector_ty.kind().known_simd().ok_or_else(no_value)?;
    let lane = match (op, literal) {
        (ParamOp::IntLiteralConvert, CtValue::PopIntLiteral(value)) => {
            CtLane::of_int_literal(value, dtype)
        }
        (ParamOp::FloatLiteralConvert, CtValue::PopFloatLiteral(value)) => {
            CtLane::of_float_literal(value, dtype)
        }
        _ => None,
    }
    .ok_or_else(no_value)?;
    let width = usize::try_from(width).map_err(|_| no_value())?;
    let vector = CtValue::Simd {
        dtype,
        lanes: vec![lane; width],
    };
    Ok(vector.clone().materialize_as(&vector_ty).unwrap_or(vector))
}

/// A `#pop` attribute over a concrete `!pop.int_literal` or
/// `!pop.float_literal`.
///
/// `int_to_float_literal` and `float_to_int_literal` (which truncates toward
/// zero) change the literal's kind, and the `float_literal_isa` predicates
/// test a finite literal, which is never not a number or infinite.
pub fn fold_literal_attribute(op: ParamOp, literal: &CtValue) -> Result<CtValue, ParamError> {
    match (op, literal) {
        (ParamOp::IntToFloatLiteral, CtValue::PopIntLiteral(value)) => {
            Ok(CtValue::PopFloatLiteral(FloatLiteral::from_int(value)))
        }
        (ParamOp::FloatToIntLiteral, CtValue::PopFloatLiteral(value)) => {
            Ok(CtValue::PopIntLiteral(value.trunc_to_int()))
        }
        (ParamOp::FloatLiteralIsNan, CtValue::PopFloatLiteral(_)) => Ok(CtValue::Bool(false)),
        (ParamOp::FloatLiteralIsNegZero, CtValue::PopFloatLiteral(value)) => {
            Ok(CtValue::Bool(value.is_negative_zero()))
        }
        (ParamOp::FloatLiteralIsNormal, CtValue::PopFloatLiteral(value)) => {
            Ok(CtValue::Bool(!value.is_negative_zero()))
        }
        _ => Err(unsupported(&format!(
            "'{}' expects a compile-time literal attribute, found '{literal}'",
            op.name()
        ))),
    }
}

/// `pop.string.size` over a concrete `!kgen.string`: its byte length as
/// the `!kgen.scalar<index>` storage of an `Int`.
pub fn fold_string_size(string: &CtValue) -> Result<CtValue, ParamError> {
    match string {
        CtValue::KgenString(text) => i64::try_from(text.len())
            .map(CtValue::Int)
            .map_err(|_| unsupported("'pop.string.size' reads a string too long for an 'Int'")),
        _ => Err(unsupported(&format!(
            "'pop.string.size' expects a compile-time '{}'",
            crate::types::KGEN_STRING_TYPE_SPELLING
        ))),
    }
}

/// `pop.string.address` over a concrete `!kgen.string`: a pointer to its
/// bytes and their nul terminator, frozen as the memory a literal's static
/// bytes are.
pub fn fold_string_address(string: &CtValue) -> Result<CtValue, ParamError> {
    let CtValue::KgenString(text) = string else {
        return Err(unsupported(&format!(
            "'pop.string.address' expects a compile-time '{}'",
            crate::types::KGEN_STRING_TYPE_SPELLING
        )));
    };
    let byte = |byte: u8| {
        Some(CtValue::Simd {
            dtype: Dtype::UInt8,
            lanes: vec![CtLane::Int(i128::from(byte))],
        })
    };
    Ok(CtValue::Pointer {
        memory: Some(text.bytes().chain([0]).map(byte).collect()),
        offset: 0,
    })
}

/// `pop.simd.splat` or `pop.cast` of the one-lane `value` at the
/// `!kgen.simd` storage type `ty`.
///
/// Its lane converts to the dtype of the vector `ty` stores
/// ([`crate::mlir::cast_lane`]), an exact literal by the literal rule
/// ([`CtLane::from_value`]), in every lane, held as [`fold_literal_convert`]
/// holds a vector.
pub fn fold_lane_op(
    op: super::ParamOp,
    ty: &crate::types::Ty,
    value: &CtValue,
) -> Result<CtValue, ParamError> {
    let no_value = || {
        unsupported(&format!(
            "'{}' of '{value}' at '{ty}' has no compile-time value",
            op.name()
        ))
    };
    let vector_ty = crate::types::storage_value_ty(ty);
    let (dtype, width) = vector_ty.kind().known_simd().ok_or_else(no_value)?;
    let lane = match value {
        CtValue::IntLiteral(_) | CtValue::FloatLiteral(_) => CtLane::from_value(value, dtype),
        scalar => CtLane::of_scalar(scalar).map(|(source, lane)| {
            CtLane::of_lane(crate::mlir::cast_lane(source, dtype, lane.lane()))
        }),
    }
    .ok_or_else(no_value)?;
    let width = usize::try_from(width).map_err(|_| no_value())?;
    let vector = CtValue::Simd {
        dtype,
        lanes: vec![lane; width],
    };
    Ok(vector.clone().materialize_as(&vector_ty).unwrap_or(vector))
}

/// The integer a concrete value denotes, across the integer kinds.
pub fn integer_value(value: &CtValue) -> Option<IntLiteral> {
    match value {
        CtValue::Int(value) | CtValue::Index(value) => Some((*value).into()),
        CtValue::UInt(value) => Some((*value).into()),
        CtValue::IntLiteral(value) => Some(value.clone()),
        _ => None,
    }
}

/// `value` as `width` lanes of `dtype`, or `None` for a value that is none
/// of these.
///
/// A SIMD value of that shape is its lanes; a width-1 SIMD value, a literal,
/// or a `Bool` into `bool` lanes splats, as the VM splats them (upstream's
/// splat `SIMD.__init__`).
pub fn splat_lanes(value: &CtValue, dtype: Dtype, width: usize) -> Option<Vec<CtLane>> {
    let lane = match value {
        CtValue::Simd { dtype: own, lanes } if *own == dtype && lanes.len() == width => {
            return Some(lanes.clone());
        }
        CtValue::Simd { dtype: own, lanes } if *own == dtype && lanes.len() == 1 => {
            lanes[0].clone()
        }
        CtValue::IntLiteral(literal) => CtLane::of_int_literal(literal, dtype)?,
        CtValue::FloatLiteral(literal) => CtLane::of_float_literal(literal, dtype)?,
        CtValue::Bool(value) if dtype == Dtype::Bool => CtLane::Bool(*value),
        _ => return None,
    };
    Some(vec![lane; width])
}

/// Fold `a op b` over two machine `Int`s or `index`es, wrapping at 64 bits.
pub fn fold_int(op: InfixOp, a: i64, b: i64) -> Result<i64, ParamError> {
    match op {
        // `SIMD.__pow__`'s `_powi`, over the exponent cast to `Int32`.
        InfixOp::Pow => {
            return Ok(match b as i32 {
                exponent if exponent < 0 => match a {
                    1 => 1,
                    -1 if exponent % 2 == 0 => 1,
                    -1 => -1,
                    _ => 0,
                },
                exponent => a.wrapping_pow(exponent.unsigned_abs()),
            });
        }
        InfixOp::Div if b == 0 => return Err(zero_divisor(a, b)),
        InfixOp::Shl | InfixOp::Shr => {
            shift_amount(b)?;
        }
        _ => {}
    }
    match operator_lane(op, Dtype::Int, Lane::Int(a.into()), Lane::Int(b.into())) {
        Some(Lane::Int(lane)) => Ok(lane as i64),
        _ => Err(unsupported("unsupported compile-time operator")),
    }
}

/// Fold `a op b` over two machine `UInt`s, wrapping at 64 bits.
pub fn fold_uint(op: InfixOp, a: u64, b: u64) -> Result<u64, ParamError> {
    match op {
        // `SIMD.__pow__`'s `_powi`, over the exponent cast to `Int32`.
        InfixOp::Pow => {
            return Ok(match b as i32 {
                exponent if exponent < 0 => match a {
                    1 => 1,
                    u64::MAX if exponent % 2 == 0 => 1,
                    u64::MAX => u64::MAX,
                    _ => 0,
                },
                exponent => a.wrapping_pow(exponent.unsigned_abs()),
            });
        }
        InfixOp::Div if b == 0 => return Err(zero_divisor(a, b)),
        InfixOp::Shl | InfixOp::Shr => {
            shift_amount(i64::try_from(b).unwrap_or(-1))?;
        }
        _ => {}
    }
    match operator_lane(op, Dtype::UInt, Lane::Int(a.into()), Lane::Int(b.into())) {
        Some(Lane::Int(lane)) => Ok(lane as u64),
        _ => Err(unsupported("unsupported compile-time operator")),
    }
}

/// An exact number a fold of literals gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExactNumber {
    Int(IntLiteral),
    Float(FloatLiteral),
}

/// Fold `a op b` over two exact integers: an integer, or `/`'s exact
/// quotient.
pub fn fold_int_literal(
    op: InfixOp,
    a: &IntLiteral,
    b: &IntLiteral,
) -> Result<ExactNumber, ParamError> {
    let value = match op {
        InfixOp::Add => Some(ExactNumber::Int(a.add(b))),
        InfixOp::Sub => Some(ExactNumber::Int(a.sub(b))),
        InfixOp::Mul => Some(ExactNumber::Int(a.mul(b))),
        InfixOp::Div => FloatLiteral::from_int(a)
            .div(&FloatLiteral::from_int(b))
            .map(ExactNumber::Float),
        InfixOp::FloorDiv => a.floor_div(b).map(ExactNumber::Int),
        InfixOp::Mod => a.floor_mod(b).map(ExactNumber::Int),
        InfixOp::Pow => a.pow(b).map(ExactNumber::Int),
        InfixOp::Shl => a.shl(b).map(ExactNumber::Int),
        InfixOp::Shr => a.shr(b).map(ExactNumber::Int),
        InfixOp::BitAnd => Some(ExactNumber::Int(a.bitand(b))),
        InfixOp::BitOr => Some(ExactNumber::Int(a.bitor(b))),
        InfixOp::BitXor => Some(ExactNumber::Int(a.bitxor(b))),
        _ => return Err(unsupported("unsupported exact compile-time operator")),
    };
    value.ok_or_else(|| arithmetic("invalid exact compile-time arithmetic"))
}

/// Fold `a op b` over two exact rationals.
pub fn fold_float_literal(
    op: InfixOp,
    a: &FloatLiteral,
    b: &FloatLiteral,
) -> Result<FloatLiteral, ParamError> {
    let value = match op {
        InfixOp::Add => Some(a.add(b)),
        InfixOp::Sub => Some(a.sub(b)),
        InfixOp::Mul => Some(a.mul(b)),
        InfixOp::Div => a.div(b),
        InfixOp::FloorDiv => a.floor_div(b),
        InfixOp::Mod => a.floor_mod(b),
        _ => {
            return Err(unsupported("unsupported exact compile-time float operator"));
        }
    };
    value.ok_or_else(|| arithmetic("invalid exact compile-time arithmetic"))
}

/// The machine `Int` a literal beside one converts to.
pub fn machine_int(value: &IntLiteral) -> Result<i64, ParamError> {
    value
        .wrapping_signed(64)
        .ok_or_else(|| arithmetic("compile-time integer overflow"))
}

/// The machine `UInt` a literal beside one converts to.
pub fn machine_uint(value: &IntLiteral) -> Result<u64, ParamError> {
    value
        .wrapping_unsigned(64)
        .ok_or_else(|| arithmetic("compile-time integer overflow"))
}

/// The machine `Float64` a literal beside one converts to: `nearest`, unless
/// the literal has none.
pub fn machine_float(nearest: Option<f64>) -> Result<f64, ParamError> {
    nearest.ok_or_else(|| arithmetic("invalid exact compile-time arithmetic"))
}

/// Fold `a op b` over two machine `Float64`s, whose arithmetic is IEEE and
/// is never reassociated; only the four field operations fold.
pub fn fold_float(op: InfixOp, a: f64, b: f64) -> Result<f64, ParamError> {
    let lane = match op {
        InfixOp::Add | InfixOp::Sub | InfixOp::Mul | InfixOp::Div => {
            binary_lane(op, Dtype::Float64, Lane::Float(a), Lane::Float(b)).ok()
        }
        _ => None,
    };
    match lane {
        Some(Lane::Float(value)) => Ok(value),
        _ => Err(unsupported("unsupported compile-time operands")),
    }
}

/// Fold `left op right` lane by lane ([`operator_lane`]) over two vectors of
/// `dtype` lanes and one shape, `None` for an operator with no value there.
///
/// A comparison gives a `bool` mask. A shift whose amount is outside the
/// lane width is refused, since the pinned Mojo rejects it as a constant.
pub fn fold_lane_pairs(
    op: InfixOp,
    dtype: Dtype,
    left: &[CtLane],
    right: &[CtLane],
) -> Option<(Dtype, Vec<CtLane>)> {
    use InfixOp::{Eq, Ge, Gt, Le, Lt, Ne, Shl, Shr};
    let in_width = |amount: &i128| (0..i128::from(dtype.bit_width())).contains(amount);
    let lanes = left
        .iter()
        .zip(right)
        .map(|pair| match pair {
            (CtLane::Int(_), CtLane::Int(b)) if matches!(op, Shl | Shr) && !in_width(b) => None,
            (a, b) => operator_lane(op, dtype, a.lane(), b.lane()).map(CtLane::of_lane),
        })
        .collect::<Option<_>>()?;
    let compares = matches!(op, Eq | Ne | Lt | Gt | Le | Ge);
    Some((if compares { Dtype::Bool } else { dtype }, lanes))
}

/// `pop.neg` of one lane of `dtype`: a `bool` lane negates to its inversion,
/// as the pin folds it over a mask.
pub fn neg_lane(dtype: Dtype, lane: &CtLane) -> Option<CtLane> {
    match lane {
        CtLane::Bool(value) => Some(CtLane::Bool(!value)),
        lane => unary(PrefixOp::Neg, dtype, lane),
    }
}

/// Fold `left op right` over two values one of which is a `SIMD`: a width-1
/// SIMD operand or a literal splats to the other operand's shape.
fn fold_lanes(op: InfixOp, left: &CtValue, right: &CtValue) -> Result<CtValue, ParamError> {
    let shape = |value: &CtValue| match value {
        CtValue::Simd { dtype, lanes } => Some((*dtype, lanes.len())),
        _ => None,
    };
    let (dtype, width) = match (shape(left), shape(right)) {
        (Some((dtype, a)), Some((_, b))) => (dtype, a.max(b)),
        (Some(shape), None) | (None, Some(shape)) => shape,
        (None, None) => return Err(unsupported("SIMD folding expects a SIMD operand")),
    };
    splat_lanes(left, dtype, width)
        .zip(splat_lanes(right, dtype, width))
        .and_then(|(left, right)| fold_lane_pairs(op, dtype, &left, &right))
        .map(|(dtype, lanes)| CtValue::Simd { dtype, lanes })
        .ok_or_else(|| unsupported("unsupported compile-time SIMD operator"))
}

fn map_lanes(
    dtype: Dtype,
    lanes: &[CtLane],
    lane: impl Fn(&CtLane) -> Option<CtLane>,
) -> Option<CtValue> {
    lanes
        .iter()
        .map(lane)
        .collect::<Option<Vec<_>>>()
        .map(|lanes| CtValue::Simd { dtype, lanes })
}

fn exact(value: &CtValue) -> Option<FloatLiteral> {
    match value {
        CtValue::Float(bits) => FloatLiteral::from_f64(f64::from_bits(*bits)),
        CtValue::FloatLiteral(value) => Some(value.clone()),
        integer => integer_value(integer).map(|value| FloatLiteral::from_int(&value)),
    }
}

/// One lane of the source operator `op` over two lanes of `dtype`, as the
/// pin folds `SIMD`'s operator dunder: the `binary` lane its body computes
/// ([`binary_lane`]), where an integer `//` or `%` by a zero lane is the
/// zero lane the dunder selects. A float `%`, which the dunder computes
/// from a truncated quotient, does not fold.
fn operator_lane(op: InfixOp, dtype: Dtype, a: Lane, b: Lane) -> Option<Lane> {
    match (op, a, b) {
        (InfixOp::FloorDiv | InfixOp::Mod, Lane::Int(_), Lane::Int(0)) => Some(Lane::Int(0)),
        (InfixOp::Mod, Lane::Float(_), _) => None,
        _ => binary_lane(op, dtype, a, b).ok(),
    }
}

/// One `unary` lane of `op` over a lane of `dtype` ([`unary_lane`]).
fn unary(op: PrefixOp, dtype: Dtype, lane: &CtLane) -> Option<CtLane> {
    unary_lane(op, dtype, lane.lane()).ok().map(CtLane::of_lane)
}

/// The `unary` lane of `op` over a host `Int`, `UInt`, `Float64`, or
/// `Bool`, as that scalar again.
fn scalar_unary(op: PrefixOp, value: &CtValue) -> Option<CtValue> {
    let (dtype, lane) = CtLane::of_scalar(value)?;
    Some(match (value, unary(op, dtype, &lane)?) {
        (CtValue::Int(_), CtLane::Int(lane)) => CtValue::Int(lane as i64),
        (CtValue::UInt(_), CtLane::Int(lane)) => CtValue::UInt(lane as u64),
        (CtValue::Float(_), CtLane::Float(bits)) => CtValue::Float(bits),
        (CtValue::Bool(_), CtLane::Bool(lane)) => CtValue::Bool(lane),
        _ => return None,
    })
}

fn shift_amount(amount: i64) -> Result<u32, ParamError> {
    u32::try_from(amount)
        .ok()
        .filter(|amount| *amount < 64)
        .ok_or_else(|| arithmetic("invalid or resource-limited compile-time shift"))
}

/// The machine `Float64` a literal beside one converts to.
fn machine_literal(value: &CtValue) -> Result<f64, ParamError> {
    machine_float(match value {
        CtValue::IntLiteral(value) => value.to_f64(),
        CtValue::FloatLiteral(value) => value.to_f64(),
        _ => None,
    })
}

/// The bytes a frozen string view addresses, read from its storage as
/// KGEN's interpreter reads it: the view's leaves are a pointer into
/// compile-time memory of `UInt8` slots and a byte length.
fn view_bytes(view: &CtValue) -> Result<Vec<u8>, ParamError> {
    let malformed = || {
        unsupported(&format!(
            "'data_to_str' expects a string view, found {view}"
        ))
    };
    let mut leaves = Vec::new();
    flatten_fields(view, &mut leaves);
    let [
        CtValue::Pointer {
            memory: Some(memory),
            offset,
        },
        CtValue::Int(length),
    ] = leaves.as_slice()
    else {
        return Err(malformed());
    };
    let start = usize::try_from(*offset).map_err(|_| malformed())?;
    let length = usize::try_from(*length).map_err(|_| malformed())?;
    memory
        .get(start..start + length)
        .ok_or_else(malformed)?
        .iter()
        .map(|slot| match slot {
            Some(CtValue::Simd {
                dtype: Dtype::UInt8,
                lanes,
            }) if let [CtLane::Int(byte)] = lanes.as_slice() => {
                u8::try_from(*byte).map_err(|_| malformed())
            }
            _ => Err(malformed()),
        })
        .collect()
}

/// The leaves of a frozen struct value, its nested fields in declaration
/// order.
fn flatten_fields<'a>(value: &'a CtValue, leaves: &mut Vec<&'a CtValue>) {
    match value {
        CtValue::Struct { fields, .. } => {
            for (_, field) in fields {
                flatten_fields(field, leaves);
            }
        }
        _ => leaves.push(value),
    }
}

fn arithmetic(message: &str) -> ParamError {
    ParamError::Arithmetic(message.to_string())
}

/// The pin's rejection of an integer `pop.div` by zero, which it cannot
/// simplify.
fn zero_divisor(a: impl std::fmt::Display, b: impl std::fmt::Display) -> ParamError {
    ParamError::Arithmetic(format!("could not simplify operator div({a}, {b})"))
}

fn unsupported(message: &str) -> ParamError {
    ParamError::Unsupported(message.to_string())
}

/// The target and the `!kgen.string` name a `target_*` read takes.
fn target_operands<'a>(
    operation: &str,
    target: &'a CtValue,
    name: &'a CtValue,
) -> Result<(&'a crate::ct::KgenTarget, &'a str), ParamError> {
    match (target, name) {
        (CtValue::KgenTarget(target), CtValue::KgenString(name)) => Ok((target, name)),
        _ => Err(unsupported(&format!(
            "'{operation}' expects a '!kgen.target' and a '!kgen.string' name"
        ))),
    }
}

thread_local! {
    static DEFINES: RefCell<CompileTimeDefines> = RefCell::default();
}

#[cfg(test)]
mod tests {
    use super::{
        fold_comparison, fold_data_to_str, fold_get_env, fold_infix, fold_literal_attribute,
        fold_literal_convert, fold_neg, fold_string_address, fold_string_size,
        fold_target_get_field, fold_target_has_feature,
    };
    use crate::ct::{CtLane, CtValue, KgenTarget};
    use crate::param_expr::ParamOp;
    use crate::symbol_ref::SymbolRef;
    use mojito_ast::ast::{Dtype, InfixOp};
    use mojito_common::literal::{FloatLiteral, IntLiteral};

    fn lane(dtype: Dtype, lane: CtLane) -> CtValue {
        CtValue::Simd {
            dtype,
            lanes: vec![lane],
        }
    }

    /// The pin folds a mixed literal operation of these four alone.
    #[test]
    fn an_int_literal_beside_a_float_literal_folds() {
        let float = |text| {
            CtValue::FloatLiteral(FloatLiteral::parse_decimal(text).expect("a float literal"))
        };
        let seven = CtValue::IntLiteral(IntLiteral::from(7_i64));
        for (op, folded) in [
            (InfixOp::Add, "9.5"),
            (InfixOp::Sub, "4.5"),
            (InfixOp::Mul, "17.5"),
            (InfixOp::Div, "2.8"),
        ] {
            assert_eq!(
                fold_infix(op, &seven, &float("2.5")).ok(),
                Some(float(folded)),
                "7 {op:?} 2.5"
            );
        }
        for op in [InfixOp::FloorDiv, InfixOp::Mod, InfixOp::Pow] {
            assert!(
                fold_infix(op, &seven, &float("2.5")).is_err(),
                "7 {op:?} 2.5"
            );
        }
    }

    #[test]
    fn an_undefined_define_is_absent_and_has_no_value() {
        use crate::types::{Ty, TyKind};
        let name = CtValue::KgenString("ASSERT".to_string());
        assert_eq!(
            fold_get_env(&Ty::bool(), &name).ok(),
            Some(CtValue::Bool(false))
        );
        for ty in [TyKind::KgenString.into(), Ty::index()] {
            assert!(
                fold_get_env(&ty, &name).is_err_and(|error| error
                    .to_string()
                    .contains("define 'ASSERT' does not exist"))
            );
        }
    }

    #[test]
    fn a_define_reads_as_given_within_its_scope() {
        use crate::types::{Ty, TyKind};
        let name = CtValue::KgenString("N".to_string());
        let defines = std::sync::Arc::new(std::collections::BTreeMap::from([(
            "N".to_string(),
            "3".to_string(),
        )]));
        super::with_compile_time_defines(&defines, || {
            assert_eq!(
                fold_get_env(&Ty::bool(), &name).ok(),
                Some(CtValue::Bool(true))
            );
            assert_eq!(
                fold_get_env(&TyKind::KgenString.into(), &name).ok(),
                Some(CtValue::KgenString("3".to_string()))
            );
            assert_eq!(
                fold_get_env(&Ty::index(), &name).ok(),
                Some(CtValue::Index(3))
            );
        });
        assert_eq!(
            fold_get_env(&Ty::bool(), &name).ok(),
            Some(CtValue::Bool(false))
        );
    }

    #[test]
    fn lanes_fold_by_the_vm_rule() {
        let byte = |value| lane(Dtype::UInt8, CtLane::Int(value));
        let ten = CtValue::IntLiteral(IntLiteral::from(10i64));
        assert_eq!(
            fold_infix(InfixOp::Add, &byte(250), &ten).ok(),
            Some(byte(4))
        );
        assert_eq!(
            fold_infix(InfixOp::Add, &ten, &byte(250)).ok(),
            Some(byte(4))
        );
        assert_eq!(
            fold_infix(InfixOp::Lt, &byte(3), &byte(4)).ok(),
            Some(lane(Dtype::Bool, CtLane::Bool(true)))
        );
        assert!(fold_infix(InfixOp::Shl, &byte(1), &byte(9)).is_err());
        let single = |value: f64| lane(Dtype::Float32, CtLane::Float(value.to_bits()));
        let two = CtValue::FloatLiteral(FloatLiteral::from_int(&IntLiteral::from(2i64)));
        assert_eq!(
            fold_infix(InfixOp::Mul, &single(1.5), &two).ok(),
            Some(single(3.0))
        );
        // Float lanes take `//`, as the VM's `pop.floordiv` does.
        assert_eq!(
            fold_infix(InfixOp::FloorDiv, &single(7.5), &two).ok(),
            Some(single(3.0))
        );
        assert!(fold_infix(InfixOp::Add, &byte(1), &two).is_err());
    }

    #[test]
    fn data_to_str_reads_each_view_through_its_storage() {
        let view = |text: &str, offset: i64, length: i64| CtValue::Struct {
            name: SymbolRef::new("StringSpan"),
            fields: vec![
                (
                    "_data".to_string(),
                    CtValue::Pointer {
                        memory: Some(
                            text.bytes()
                                .map(|byte| Some(lane(Dtype::UInt8, CtLane::Int(byte.into()))))
                                .collect(),
                        ),
                        offset,
                    },
                ),
                ("_size".to_string(), CtValue::Int(length)),
            ],
        };
        assert_eq!(
            fold_data_to_str(
                &view("llvm.", 0, 5),
                &CtValue::Tuple(vec![view("xctpop", 1, 5)])
            )
            .ok(),
            Some(CtValue::KgenString("llvm.ctpop".to_string()))
        );
        assert!(fold_data_to_str(&view("ab", 1, 2), &CtValue::Tuple(Vec::new())).is_err());
        assert!(fold_data_to_str(&CtValue::Int(1), &CtValue::Tuple(Vec::new())).is_err());
    }

    #[test]
    fn fold_neg_inverts_a_mask() {
        let mask = |lanes: [bool; 2]| CtValue::Simd {
            dtype: Dtype::Bool,
            lanes: lanes.into_iter().map(CtLane::Bool).collect(),
        };
        assert_eq!(
            fold_neg(&mask([true, false])).ok(),
            Some(mask([false, true]))
        );
    }

    #[test]
    fn fold_comparison_reads_the_mask_as_the_dunder() {
        let ints = |lanes: [i64; 4]| CtValue::Simd {
            dtype: Dtype::Int32,
            lanes: lanes
                .into_iter()
                .map(|value| CtLane::Int(i128::from(value)))
                .collect(),
        };
        let three = CtValue::IntLiteral(IntLiteral::from(3i64));
        let fold = |op, left: &CtValue, right: &CtValue| fold_comparison(op, left, right).ok();
        assert_eq!(
            fold(InfixOp::Lt, &ints([4, 1, 4, 4]), &three),
            Some(CtValue::Bool(true))
        );
        assert_eq!(
            fold(InfixOp::Lt, &ints([4, 4, 4, 4]), &three),
            Some(CtValue::Bool(false))
        );
        assert_eq!(
            fold(InfixOp::Eq, &ints([1, 2, 3, 4]), &ints([1, 2, 3, 5])),
            Some(CtValue::Bool(false))
        );
        let nan = CtValue::Simd {
            dtype: Dtype::Float32,
            lanes: vec![CtLane::Float(f64::NAN.to_bits()); 2],
        };
        assert_eq!(fold(InfixOp::Ne, &nan, &nan), Some(CtValue::Bool(true)));
        assert_eq!(fold(InfixOp::Eq, &nan, &nan), Some(CtValue::Bool(false)));
        let scalar_nan = CtValue::Float(f64::NAN.to_bits());
        assert_eq!(
            fold(InfixOp::Ne, &scalar_nan, &scalar_nan),
            Some(CtValue::Bool(true))
        );
        let CtValue::Simd { lanes, .. } = fold_infix(InfixOp::Ne, &nan, &nan).unwrap() else {
            panic!("an elementwise `pop.cmp ne` is a mask");
        };
        assert_eq!(lanes, vec![CtLane::Bool(true); 2]);
    }

    #[test]
    fn string_reads_take_the_kgen_strings_bytes() {
        let string = CtValue::KgenString("héllo".to_string());
        assert_eq!(fold_string_size(&string).ok(), Some(CtValue::Int(6)));
        let memory = "héllo\0"
            .bytes()
            .map(|byte| Some(lane(Dtype::UInt8, CtLane::Int(i128::from(byte)))))
            .collect();
        assert_eq!(
            fold_string_address(&string).ok(),
            Some(CtValue::Pointer {
                memory: Some(memory),
                offset: 0,
            })
        );
        assert!(fold_string_size(&CtValue::Str("ab".to_string())).is_err());
    }

    /// `target_get_field` reads the attribute's fields and the triple's
    /// components, `unknown` where the triple has none, as the pin does for
    /// `_unknown`; `target_has_feature` is literal `+name` membership.
    #[test]
    fn target_reads_fold_over_a_closed_target() {
        let name = |text: &str| CtValue::KgenString(text.to_string());
        let target = |triple: &str, features: &str| {
            CtValue::KgenTarget(Box::new(KgenTarget {
                triple: triple.to_string(),
                stdlib_plugin: "default".to_string(),
                arch: "skylake".to_string(),
                features: features.to_string(),
                data_layout: String::new(),
                index_bit_width: 64,
                simd_bit_width: 256,
            }))
        };
        let host = target("x86_64-unknown-linux-gnu", "+avx2,+sse4.1,-avx512f");
        assert_eq!(
            fold_target_get_field(&host, &name("triple_arch")).ok(),
            Some(name("x86_64"))
        );
        assert_eq!(
            fold_target_get_field(&host, &name("os")).ok(),
            Some(name("linux"))
        );
        assert_eq!(
            fold_target_get_field(&host, &name("simd_bit_width")).ok(),
            Some(CtValue::Index(256))
        );
        assert_eq!(
            fold_target_get_field(&host, &name("stdlib_plugin")).ok(),
            Some(name("default"))
        );
        let empty = target("", "");
        assert_eq!(
            fold_target_get_field(&empty, &name("os")).ok(),
            Some(name("unknown"))
        );
        assert_eq!(
            fold_target_get_field(&empty, &name("triple")).ok(),
            Some(name(""))
        );
        assert_eq!(
            fold_target_has_feature(&host, &name("sse4.1")).ok(),
            Some(CtValue::Bool(true))
        );
        for absent in ["avx512f", "sse4", "avx"] {
            assert_eq!(
                fold_target_has_feature(&host, &name(absent)).ok(),
                Some(CtValue::Bool(false))
            );
        }
        assert!(fold_target_get_field(&host, &name("features")).is_err());
        assert!(fold_target_has_feature(&name("x"), &name("avx")).is_err());
    }

    /// A `#kgen.target` attribute's text reads back as the target it spells,
    /// an omitted `stdlib_plugin` reading `default` as at the pin, and one
    /// missing a required field or repeating a field reads as nothing.
    #[test]
    fn target_attribute_text_round_trips() {
        let target = KgenTarget::parse(
            "triple = \"\", arch = \"\", features = \"\", data_layout=\"\",\
             index_bit_width = 0,simd_bit_width = 0",
        )
        .expect("upstream's `_empty_target` parses");
        let text = target.to_string();
        let body = text
            .strip_prefix("#kgen.target<")
            .and_then(|body| body.strip_suffix('>'))
            .expect("the display is the attribute");
        assert_eq!(target.stdlib_plugin, "default");
        assert_eq!(KgenTarget::parse(body), Some(target));
        let cuda = KgenTarget::parse(
            "triple = \"\", stdlib_plugin = \"cuda\", arch = \"\", features = \"\", \
             data_layout=\"\",index_bit_width = 0,simd_bit_width = 0",
        )
        .expect("a spelled `stdlib_plugin` parses");
        assert_eq!(cuda.stdlib_plugin, "cuda");
        let text = cuda.to_string();
        let body = text
            .strip_prefix("#kgen.target<")
            .and_then(|body| body.strip_suffix('>'))
            .expect("the display is the attribute");
        assert_eq!(KgenTarget::parse(body), Some(cuda));
        assert_eq!(
            KgenTarget::parse(&format!("{body}, stdlib_plugin = \"x\"")),
            None
        );
        assert_eq!(KgenTarget::parse("triple = \"\""), None);
        assert_eq!(KgenTarget::parse(&format!("{body}, arch = \"x\"")), None);
    }

    #[test]
    fn literal_attributes_wrap_truncate_and_test_the_literal() {
        let int = |text: &str| CtValue::PopIntLiteral(IntLiteral::parse_radix(text, 10).unwrap());
        let float = |text: &str, negative: bool| {
            let value = FloatLiteral::parse_decimal(text).unwrap();
            CtValue::PopFloatLiteral(if negative { value.neg() } else { value })
        };
        let fold = |op, value: &CtValue| fold_literal_attribute(op, value).ok();
        let simd = |dtype, width| {
            crate::types::Ty::simd(
                crate::types::SimdDtype::Known(dtype),
                crate::types::SimdWidth::Known(width),
            )
        };
        let convert =
            |op, ty: crate::types::Ty, value: &CtValue| fold_literal_convert(op, &ty, value).ok();
        assert_eq!(
            convert(
                ParamOp::IntLiteralConvert,
                simd(Dtype::Int, 1),
                &int("1000000000000000000000000000000")
            ),
            Some(CtValue::Int(5_076_944_270_305_263_616))
        );
        let float32 = |width| simd(Dtype::Float32, width);
        assert_eq!(
            convert(
                ParamOp::FloatLiteralConvert,
                float32(2),
                &float("1.0000000596046448", false)
            ),
            Some(CtValue::Simd {
                dtype: Dtype::Float32,
                lanes: vec![CtLane::Float(f64::from(1.000_000_1_f32).to_bits()); 2],
            })
        );
        assert_eq!(
            convert(ParamOp::IntLiteralConvert, simd(Dtype::Bool, 1), &int("2")),
            Some(CtValue::Simd {
                dtype: Dtype::Bool,
                lanes: vec![CtLane::Bool(true)],
            })
        );
        assert!(
            convert(
                ParamOp::FloatLiteralConvert,
                simd(Dtype::Int8, 1),
                &float("2.5", false)
            )
            .is_none()
        );
        assert_eq!(
            fold(ParamOp::FloatToIntLiteral, &float("3.7", true)),
            Some(int("-3"))
        );
        assert_eq!(
            fold(ParamOp::IntToFloatLiteral, &int("2")),
            Some(float("2", false))
        );
        let negative_zero = float("0", true);
        assert_eq!(
            fold(ParamOp::FloatLiteralIsNegZero, &negative_zero),
            Some(CtValue::Bool(true))
        );
        assert_eq!(
            fold(ParamOp::FloatLiteralIsNormal, &negative_zero),
            Some(CtValue::Bool(false))
        );
        assert_eq!(
            fold(ParamOp::FloatLiteralIsNan, &float("2.5", false)),
            Some(CtValue::Bool(false))
        );
        assert!(convert(ParamOp::IntLiteralConvert, float32(1), &float("2.5", false)).is_none());
    }

    #[test]
    fn literal_binary_attributes_fold_exactly() {
        let int = |text: &str| CtValue::PopIntLiteral(IntLiteral::parse_radix(text, 10).unwrap());
        let float =
            |text: &str| CtValue::PopFloatLiteral(FloatLiteral::parse_decimal(text).unwrap());
        let fold = |op, left: &CtValue, right: &CtValue| fold_comparison(op, left, right).ok();
        assert_eq!(
            fold(InfixOp::Add, &int("9223372036854775807"), &int("1")),
            Some(int("9223372036854775808"))
        );
        assert_eq!(fold(InfixOp::Pow, &int("2"), &int("10")), Some(int("1024")));
        assert_eq!(
            fold(InfixOp::FloorDiv, &int("-7"), &int("2")),
            Some(int("-4"))
        );
        assert_eq!(
            fold(InfixOp::FloorDiv, &int("10"), &int("0")),
            Some(int("0"))
        );
        assert_eq!(fold(InfixOp::Mod, &int("10"), &int("0")), Some(int("0")));
        assert_eq!(fold(InfixOp::Shl, &int("1"), &int("3")), Some(int("8")));
        assert_eq!(
            fold(InfixOp::Lt, &int("2"), &int("3")),
            Some(CtValue::Bool(true))
        );
        assert_eq!(
            fold(InfixOp::Ne, &int("2"), &int("2")),
            Some(CtValue::Bool(false))
        );
        assert_eq!(
            fold(InfixOp::Div, &float("7"), &float("2")),
            Some(float("3.5"))
        );
        assert_eq!(
            fold(InfixOp::Ge, &float("2.5"), &float("2.5")),
            Some(CtValue::Bool(true))
        );
    }
}
