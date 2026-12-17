//! The lanes `lower-pop-to-llvm` computes, by the [`ScalarTy`] its
//! operands are held as, each as the MIR lowering computes its MIR form:
//! a `binary` as `lower/binops.rs` does, a compare as `lower_compare`, a
//! `pop` op as the scalar path of `lower_pop`, and `unary -` as
//! `lower_unop`.
//!
//! - Integer arithmetic wraps; a shift masks its count to the lane width.
//! - `/` and `pop.rem` on integer lanes trap on a zero divisor, the
//!   overflowing `MIN / -1` divided by one so it wraps; `//` traps on
//!   `Int` and `UInt`, and on a sized integer lane yields zero, as
//!   upstream's `SIMD.__floordiv__` does.
//! - `Float16` and `Float32` binary arithmetic computes at `f64` and rounds
//!   once to the lane, as the VM does; a `pop` op computes a `Float32` lane
//!   at its own width and a `Float16` lane at `f64`.
//! - `pop.cast` converts a lane as the scalar path of `lower_simd_cast`
//!   does, a float to an integer lane saturating at `i128`.
//!
//! Over an LLVM vector of [`Site::lanes`] lanes each computes as
//! `lower/simd.rs` computes its vector form: every constant splats, every
//! intrinsic is named for the vector, a trap's condition is any lane's,
//! `Float32` binary arithmetic computes at `f32`, as rounding the `f64`
//! result once gives the same lanes, and a float to integer cast takes
//! [`Site::float_to_int_lanes`]. A vector's `Int` and `UInt` lanes are
//! 64-bit sized lanes ([`super::simd::vector_lane`]).

use std::cmp::Ordering;

use pliron::builtin::attributes::StringAttr;
use pliron::builtin::types::{FP64Type, IntegerType, Signedness};
use pliron::context::Context;
use pliron::op::Op;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron_llvm::attributes::{FastmathFlagsAttr, ICmpPredicateAttr};
use pliron_llvm::op_interfaces::{
    BinArithOp, CastOpInterface, CastOpWithNNegInterface, FastMathFlags,
    FloatBinArithOpWithFastMathFlags, IntBinArithOpWithOverflowFlag,
};
use pliron_llvm::ops::{
    AShrOp, AddOp, AndOp, CallIntrinsicOp, FAddOp, FCmpOp, FDivOp, FMulOp, FNegOp, FPExtOp,
    FPTruncOp, FRemOp, FSubOp, ICmpOp, LShrOp, MulOp, OrOp, SDivOp, SExtOp, SIToFPOp, SRemOp,
    SelectOp, ShlOp, SubOp, TruncOp as LlvmTruncOp, UDivOp, UIToFPOp, URemOp, XorOp, ZExtOp,
};
use pliron_llvm::types::{FuncType, VectorType, VectorTypeKind};

use mojito_ast::ast::{Dtype, InfixOp};
use mojito_types::mlir::{CmpPredicate, PopOp};

use super::{Site, i1};
use crate::TrapCategory;
use crate::kgen_to_llvm::llvm_lowering_utils::integer;
use crate::lower::{
    ScalarTy, float_predicate, lane_suffix, no_overflow_flags, signed_predicate, unsigned_predicate,
};

impl Site<'_, '_> {
    /// MIR's `binary` of `operator` over `scalar` lanes, under `fastmath`.
    pub(super) fn binary(
        &mut self,
        ctx: &mut Context,
        operator: InfixOp,
        scalar: ScalarTy,
        (lhs, rhs): (Value, Value),
        fastmath: FastmathFlagsAttr,
    ) -> Result<Value> {
        match scalar {
            ScalarTy::Bool => match operator {
                InfixOp::BitAnd | InfixOp::BitOr | InfixOp::BitXor => {
                    Ok(self.bitwise(ctx, operator, lhs, rhs))
                }
                _ => Err(self.unsupported_operator(ctx, operator, scalar)),
            },
            ScalarTy::Float64 => self.float_binary(ctx, operator, scalar, (lhs, rhs), fastmath),
            ScalarTy::Sized(Dtype::Float32) if self.lanes.is_some() => {
                self.float_binary(ctx, operator, scalar, (lhs, rhs), fastmath)
            }
            ScalarTy::Sized(dtype) if dtype.is_narrow_float() => {
                let (lhs, rhs) = (self.widen(ctx, lhs), self.widen(ctx, rhs));
                let wide = self.narrow_float_binary(ctx, operator, scalar, (lhs, rhs), fastmath)?;
                Ok(self.round(ctx, scalar, wide))
            }
            ScalarTy::Int | ScalarTy::UInt | ScalarTy::Sized(_) => {
                self.int_binary(ctx, operator, scalar, lhs, rhs)
            }
            ScalarTy::Ptr(_) | ScalarTy::Dtype => {
                Err(self.unsupported_operator(ctx, operator, scalar))
            }
        }
    }

    /// A compare of `scalar` lanes under `predicate`, as `lower_compare`
    /// does: `Bool` orders unsigned, a `DType` or a pointer compares by
    /// identity, an integer by its signedness unless the predicate names
    /// an unsigned ordering, and a float under `pop.cmp`'s predicates,
    /// every one but the unordered `!=` false for a NaN operand.
    pub(super) fn compare(
        &mut self,
        ctx: &mut Context,
        predicate: CmpPredicate,
        scalar: ScalarTy,
        lhs: Value,
        rhs: Value,
    ) -> Result<Value> {
        let (operator, unsigned) = ordering(predicate);
        let identity = matches!(operator, InfixOp::Eq | InfixOp::Ne);
        let integer_predicate = match scalar {
            ScalarTy::Dtype | ScalarTy::Ptr(_) if !identity => {
                return Err(self.unsupported_operator(ctx, operator, scalar));
            }
            ScalarTy::Float64 | ScalarTy::Sized(Dtype::Float16 | Dtype::Float32) => {
                if unsigned {
                    return Err(self.unsupported_operator(ctx, operator, scalar));
                }
                let compare = FCmpOp::new(ctx, float_predicate(operator), lhs, rhs);
                compare.set_fast_math_flags(ctx, FastmathFlagsAttr::default());
                return Ok(self.push(ctx, compare.get_operation()));
            }
            ScalarTy::Bool | ScalarTy::Dtype | ScalarTy::Ptr(_) => unsigned_predicate(operator),
            _ if unsigned || scalar.int_shape().is_some_and(|(_, signed)| !signed) => {
                unsigned_predicate(operator)
            }
            _ => signed_predicate(operator),
        };
        Ok(self.icmp(ctx, integer_predicate, lhs, rhs))
    }

    /// MIR's `pop` of `op` over `scalar` lanes, under `fastmath`: a float
    /// lane by its intrinsic, a `bool` lane's `max` and `min` as `or` and
    /// `and`, and an integer lane as `pop_int_value` computes it.
    pub(super) fn pop(
        &mut self,
        ctx: &mut Context,
        op: PopOp,
        scalar: ScalarTy,
        values: Vec<Value>,
        fastmath: FastmathFlagsAttr,
    ) -> Result<Value> {
        match (scalar, op, values.as_slice()) {
            (ScalarTy::Float64, ..) => self.float_pop(ctx, op, Dtype::Float64, values, fastmath),
            (ScalarTy::Sized(Dtype::Float32), ..) => {
                self.float_pop(ctx, op, Dtype::Float32, values, fastmath)
            }
            (ScalarTy::Sized(Dtype::Float16), ..) => {
                let wide = values
                    .into_iter()
                    .map(|value| self.widen(ctx, value))
                    .collect();
                let result = self.float_pop(ctx, op, Dtype::Float64, wide, fastmath)?;
                Ok(self.round(ctx, scalar, result))
            }
            (ScalarTy::Bool, PopOp::Max, [a, b]) => Ok(self.bitwise(ctx, InfixOp::BitOr, *a, *b)),
            (ScalarTy::Bool, PopOp::Min, [a, b]) => Ok(self.bitwise(ctx, InfixOp::BitAnd, *a, *b)),
            (ScalarTy::Int | ScalarTy::UInt | ScalarTy::Sized(_), ..) => {
                self.int_pop(ctx, op, scalar, &values)
            }
            _ => Err(self.refuse(
                ctx,
                &format!("`pop.{}` over {} lanes", op.mnemonic(), scalar.name()),
            )),
        }
    }

    /// MIR's `unary -` of a `scalar` lane: `0 - x` on a signed integer,
    /// which wraps, and `fneg` on a float.
    pub(super) fn neg(
        &mut self,
        ctx: &mut Context,
        scalar: ScalarTy,
        value: Value,
    ) -> Result<Value> {
        match scalar {
            ScalarTy::Float64 | ScalarTy::Sized(Dtype::Float16 | Dtype::Float32) => {
                let neg =
                    FNegOp::new_with_fast_math_flags(ctx, value, FastmathFlagsAttr::default());
                Ok(self.push(ctx, neg.get_operation()))
            }
            ScalarTy::Int | ScalarTy::Sized(_) => {
                let zero = self.lane_constant(ctx, scalar, 0);
                let neg = SubOp::new_with_overflow_flag(ctx, zero, value, no_overflow_flags());
                Ok(self.push(ctx, neg.get_operation()))
            }
            _ => Err(self.refuse(ctx, &format!("on a `{}` operand", scalar.name()))),
        }
    }

    /// `pop.cast` of a `source` lane `value` to a `target` lane, as the
    /// MIR lowering's scalar `lower_simd_cast` computes it: an integer
    /// lane resizes along its value, a float target converts through
    /// `f64` and a narrow one rounds once, and a float to an integer lane
    /// truncates toward zero saturating at `i128` before it wraps. A
    /// `bool` lane casts as `bool_lane_cast` does: it widens to a `0` or
    /// `1` byte, and a lane cast to `bool` is its low bit, a float lane's
    /// taken from its `Int64` cast.
    pub(super) fn numeric_cast(
        &mut self,
        ctx: &mut Context,
        source: ScalarTy,
        target: ScalarTy,
        value: Value,
    ) -> Result<Value> {
        match (source, target) {
            (ScalarTy::Bool, ScalarTy::Bool) => Ok(value),
            (ScalarTy::Bool, _) => {
                let byte = self.resize(ctx, value, (1, false), 8);
                self.numeric_cast(ctx, ScalarTy::Sized(Dtype::UInt8), target, byte)
            }
            (_, ScalarTy::Bool) => {
                let (int, from) = if let Some(from) = source.int_shape() {
                    (value, from)
                } else {
                    let int64 = ScalarTy::Sized(Dtype::Int64);
                    (self.numeric_cast(ctx, source, int64, value)?, (64, true))
                };
                Ok(self.resize(ctx, int, from, 1))
            }
            (_, ScalarTy::Float64) => self.float_value(ctx, source, value),
            (_, ScalarTy::Sized(dtype)) if dtype.is_narrow_float() => {
                let wide = self.float_value(ctx, source, value)?;
                Ok(self.round(ctx, target, wide))
            }
            _ => {
                let Some((bits, _)) = target.int_shape() else {
                    return Err(self.refuse(ctx, &format!("to a `{}` lane", target.name())));
                };
                if let Some(from) = source.int_shape() {
                    return Ok(self.resize(ctx, value, from, bits));
                }
                if self.lanes.is_some() {
                    return self.float_to_int_lanes(ctx, source, value, bits);
                }
                let wide = self.float_value(ctx, source, value)?;
                let saturated = self.saturated_i128(ctx, wide);
                Ok(self.resize(ctx, saturated, (128, true), bits))
            }
        }
    }

    /// `llvm.fptosi.sat.i128.f64` of the `f64` lane `value`: Rust's
    /// saturating `as i128`.
    pub(super) fn saturated_i128(&mut self, ctx: &mut Context, value: Value) -> Value {
        let i128_ty = IntegerType::get(ctx, 128, Signedness::Signless).into();
        let f64_ty = FP64Type::get(ctx).into();
        let fn_ty = FuncType::get(ctx, i128_ty, vec![f64_ty], false);
        let name = StringAttr::new("llvm.fptosi.sat.i128.f64".to_string());
        let op = CallIntrinsicOp::new(ctx, name, fn_ty, vec![value]).get_operation();
        self.push(ctx, op)
    }

    /// The `icmp` of `lhs` and `rhs` under `predicate`.
    pub(super) fn icmp(
        &mut self,
        ctx: &mut Context,
        predicate: ICmpPredicateAttr,
        lhs: Value,
        rhs: Value,
    ) -> Value {
        {
            let op = ICmpOp::new(ctx, predicate, lhs, rhs).get_operation();
            self.push(ctx, op)
        }
    }

    /// The integer `value` at `scalar`'s lane width, truncated to it, in
    /// every lane of a vector of [`Self::lanes`].
    pub(super) fn lane_constant(
        &mut self,
        ctx: &mut Context,
        scalar: ScalarTy,
        value: u64,
    ) -> Value {
        let bits = match scalar {
            ScalarTy::Bool => 1,
            _ => scalar.int_shape().map_or(64, |(bits, _)| bits),
        };
        let value = if bits < 64 {
            value & ((1 << bits) - 1)
        } else {
            value
        };
        let lane = integer(ctx, self.rewriter, &self.loc, bits, value);
        self.splat_lanes(ctx, lane)
    }

    /// The LLVM type of [`Self::lanes`] lanes of type `lane`, or `lane`
    /// itself while the op computes scalars.
    pub(super) fn shaped(&self, ctx: &Context, lane: TypeHandle) -> TypeHandle {
        self.lanes.map_or(lane, |width| {
            VectorType::get(ctx, lane, width, VectorTypeKind::Fixed).into()
        })
    }

    /// LLVM's overloaded-intrinsic suffix for a lane of `dtype`, or for a
    /// vector of [`Self::lanes`] of them (`v4f32`), as `lane_mangle`
    /// names it.
    pub(super) fn mangle(&self, dtype: Dtype) -> String {
        self.lanes.map_or_else(
            || lane_suffix(dtype),
            |width| format!("v{width}{}", lane_suffix(dtype)),
        )
    }

    /// The call of the LLVM intrinsic `name` over `operands`, each and
    /// its result of type `ty`, carrying `fastmath` when it sets a flag.
    pub(super) fn intrinsic(
        &mut self,
        ctx: &mut Context,
        name: &str,
        ty: TypeHandle,
        operands: Vec<Value>,
        fastmath: FastmathFlagsAttr,
    ) -> Value {
        let fn_ty = FuncType::get(ctx, ty, vec![ty; operands.len()], false);
        let call = CallIntrinsicOp::new(ctx, StringAttr::new(name.to_string()), fn_ty, operands);
        if fastmath != FastmathFlagsAttr::default() {
            call.set_attr_llvm_intrinsic_fastmath_flags(ctx, fastmath);
        }
        self.push(ctx, call.get_operation())
    }

    /// The narrow float `value` widened, exactly, to `f64`.
    pub(super) fn widen(&mut self, ctx: &mut Context, value: Value) -> Value {
        let f64_ty = self.shaped(ctx, FP64Type::get(ctx).into());
        let widen = FPExtOp::new(ctx, value, f64_ty);
        widen.set_fast_math_flags(ctx, FastmathFlagsAttr::default());
        self.push(ctx, widen.get_operation())
    }

    /// The integer `value` of `from`'s width and signedness resized to
    /// `to` bits along its value, as the VM wraps it at the new width.
    pub(super) fn resize(
        &mut self,
        ctx: &mut Context,
        value: Value,
        from: (u32, bool),
        to: u32,
    ) -> Value {
        let (bits, signed) = from;
        let ty = self.shaped(ctx, IntegerType::get(ctx, to, Signedness::Signless).into());
        let op = match to.cmp(&bits) {
            Ordering::Equal => return value,
            Ordering::Less => LlvmTruncOp::new(ctx, value, ty).get_operation(),
            Ordering::Greater if signed => SExtOp::new(ctx, value, ty).get_operation(),
            Ordering::Greater => ZExtOp::new_with_nneg(ctx, value, ty, false).get_operation(),
        };
        self.push(ctx, op)
    }

    /// `binary` on an integer lane: wrapping arithmetic, bitwise ops, a
    /// shift by its count masked to the lane width (arithmetic right on a
    /// signed lane), and the divisions.
    fn int_binary(
        &mut self,
        ctx: &mut Context,
        operator: InfixOp,
        scalar: ScalarTy,
        lhs: Value,
        rhs: Value,
    ) -> Result<Value> {
        let Some((bits, signed)) = scalar.int_shape() else {
            return Err(self.unsupported_operator(ctx, operator, scalar));
        };
        let op =
            match operator {
                InfixOp::Add => AddOp::new_with_overflow_flag(ctx, lhs, rhs, no_overflow_flags())
                    .get_operation(),
                InfixOp::Sub => SubOp::new_with_overflow_flag(ctx, lhs, rhs, no_overflow_flags())
                    .get_operation(),
                InfixOp::Mul => MulOp::new_with_overflow_flag(ctx, lhs, rhs, no_overflow_flags())
                    .get_operation(),
                InfixOp::BitAnd | InfixOp::BitOr | InfixOp::BitXor => {
                    return Ok(self.bitwise(ctx, operator, lhs, rhs));
                }
                InfixOp::Shl | InfixOp::Shr => {
                    let mask = self.lane_constant(ctx, scalar, u64::from(bits - 1));
                    let count = {
                        let op = AndOp::new(ctx, rhs, mask).get_operation();
                        self.push(ctx, op)
                    };
                    match operator {
                        InfixOp::Shl => {
                            ShlOp::new_with_overflow_flag(ctx, lhs, count, no_overflow_flags())
                                .get_operation()
                        }
                        _ if signed => AShrOp::new(ctx, lhs, count).get_operation(),
                        _ => LShrOp::new(ctx, lhs, count).get_operation(),
                    }
                }
                InfixOp::Div => return self.int_division(ctx, PopOp::Div, scalar, lhs, rhs),
                InfixOp::FloorDiv => return self.int_floor_division(ctx, scalar, lhs, rhs),
                _ => return Err(self.unsupported_operator(ctx, operator, scalar)),
            };
        Ok(self.push(ctx, op))
    }

    /// `pop.div` or `pop.rem` on an integer lane, as `pop_int_value`
    /// computes them: a trap on a zero divisor, then a truncating
    /// division whose overflowing signed `MIN / -1` divides by one.
    fn int_division(
        &mut self,
        ctx: &mut Context,
        op: PopOp,
        scalar: ScalarTy,
        lhs: Value,
        rhs: Value,
    ) -> Result<Value> {
        let signed = scalar.int_shape().is_some_and(|(_, signed)| signed);
        let zero = self.lane_constant(ctx, scalar, 0);
        let is_zero = self.icmp(ctx, ICmpPredicateAttr::EQ, rhs, zero);
        self.trap_if(ctx, is_zero, TrapCategory::DivModZero)?;
        let divisor = if signed {
            self.sanitized_divisor(ctx, scalar, lhs, rhs)
        } else {
            rhs
        };
        let op = match (op, signed) {
            (PopOp::Div, true) => SDivOp::new(ctx, lhs, divisor).get_operation(),
            (PopOp::Div, false) => UDivOp::new(ctx, lhs, divisor).get_operation(),
            (_, true) => SRemOp::new(ctx, lhs, divisor).get_operation(),
            (_, false) => URemOp::new(ctx, lhs, divisor).get_operation(),
        };
        Ok(self.push(ctx, op))
    }

    /// `//` on an integer lane: on `Int`, a trap on a zero divisor, then
    /// the truncating quotient less one when the remainder is nonzero and
    /// the operands' signs differ (`floor_div_value`); on `UInt`, a trap
    /// and `udiv`; on a sized lane, the same floor with a zero divisor
    /// yielding zero (`sized_floor_divmod_value`).
    fn int_floor_division(
        &mut self,
        ctx: &mut Context,
        scalar: ScalarTy,
        lhs: Value,
        rhs: Value,
    ) -> Result<Value> {
        let zero = self.lane_constant(ctx, scalar, 0);
        let is_zero = self.icmp(ctx, ICmpPredicateAttr::EQ, rhs, zero);
        match scalar {
            ScalarTy::Int => {
                self.trap_if(ctx, is_zero, TrapCategory::DivModZero)?;
                let divisor = self.sanitized_divisor(ctx, scalar, lhs, rhs);
                Ok(self.floor_quotient(ctx, scalar, lhs, divisor))
            }
            ScalarTy::UInt => {
                self.trap_if(ctx, is_zero, TrapCategory::DivModZero)?;
                Ok({
                    let op = UDivOp::new(ctx, lhs, rhs).get_operation();
                    self.push(ctx, op)
                })
            }
            _ => {
                let signed = scalar.int_shape().is_some_and(|(_, signed)| signed);
                let one = self.lane_constant(ctx, scalar, 1);
                let mut poison = is_zero;
                if signed {
                    let overflow = self.overflowing(ctx, scalar, lhs, rhs);
                    poison = self.bitwise(ctx, InfixOp::BitOr, poison, overflow);
                }
                let safe = {
                    let op = SelectOp::new(ctx, poison, one, rhs).get_operation();
                    self.push(ctx, op)
                };
                let value = if signed {
                    self.floor_quotient(ctx, scalar, lhs, safe)
                } else {
                    {
                        let op = UDivOp::new(ctx, lhs, safe).get_operation();
                        self.push(ctx, op)
                    }
                };
                Ok({
                    let op = SelectOp::new(ctx, is_zero, zero, value).get_operation();
                    self.push(ctx, op)
                })
            }
        }
    }

    /// The flooring quotient of the signed `lhs` by the nonzero, non
    /// overflowing `rhs`: `sdiv`, less one when the remainder is nonzero
    /// and the remainder's sign differs from the divisor's.
    fn floor_quotient(
        &mut self,
        ctx: &mut Context,
        scalar: ScalarTy,
        lhs: Value,
        rhs: Value,
    ) -> Value {
        let quotient = {
            let op = SDivOp::new(ctx, lhs, rhs).get_operation();
            self.push(ctx, op)
        };
        let remainder = {
            let op = SRemOp::new(ctx, lhs, rhs).get_operation();
            self.push(ctx, op)
        };
        let zero = self.lane_constant(ctx, scalar, 0);
        let nonzero = self.icmp(ctx, ICmpPredicateAttr::NE, remainder, zero);
        let mixed = self.bitwise(ctx, InfixOp::BitXor, remainder, rhs);
        let negative = self.icmp(ctx, ICmpPredicateAttr::SLT, mixed, zero);
        let adjust = self.bitwise(ctx, InfixOp::BitAnd, nonzero, negative);
        let one = self.lane_constant(ctx, scalar, 1);
        let less = SubOp::new_with_overflow_flag(ctx, quotient, one, no_overflow_flags());
        let less = self.push(ctx, less.get_operation());
        {
            let op = SelectOp::new(ctx, adjust, less, quotient).get_operation();
            self.push(ctx, op)
        }
    }

    /// `rhs`, or one in the overflowing signed case `MIN / -1`, where
    /// LLVM's division is poison and dividing by one gives the wrapped
    /// result.
    fn sanitized_divisor(
        &mut self,
        ctx: &mut Context,
        scalar: ScalarTy,
        lhs: Value,
        rhs: Value,
    ) -> Value {
        let overflowing = self.overflowing(ctx, scalar, lhs, rhs);
        let one = self.lane_constant(ctx, scalar, 1);
        {
            let op = SelectOp::new(ctx, overflowing, one, rhs).get_operation();
            self.push(ctx, op)
        }
    }

    /// Whether `lhs` is the signed lane's minimum and `rhs` is `-1`.
    fn overflowing(
        &mut self,
        ctx: &mut Context,
        scalar: ScalarTy,
        lhs: Value,
        rhs: Value,
    ) -> Value {
        let bits = scalar.int_shape().map_or(64, |(bits, _)| bits);
        let min = self.lane_constant(ctx, scalar, 1 << (bits - 1));
        let minus_one = self.lane_constant(ctx, scalar, u64::MAX);
        let lhs_min = self.icmp(ctx, ICmpPredicateAttr::EQ, lhs, min);
        let rhs_minus_one = self.icmp(ctx, ICmpPredicateAttr::EQ, rhs, minus_one);
        self.bitwise(ctx, InfixOp::BitAnd, lhs_min, rhs_minus_one)
    }

    /// `binary` on `f64` lanes, `scalar`'s own or widened ones: `+`, `-`,
    /// and `*` under `fastmath`, `/`, and `//` as the floor of the
    /// quotient.
    fn float_binary(
        &mut self,
        ctx: &mut Context,
        operator: InfixOp,
        scalar: ScalarTy,
        (lhs, rhs): (Value, Value),
        fastmath: FastmathFlagsAttr,
    ) -> Result<Value> {
        let plain = FastmathFlagsAttr::default();
        let op = match operator {
            InfixOp::Add => {
                FAddOp::new_with_fast_math_flags(ctx, lhs, rhs, fastmath).get_operation()
            }
            InfixOp::Sub => {
                FSubOp::new_with_fast_math_flags(ctx, lhs, rhs, fastmath).get_operation()
            }
            InfixOp::Mul => {
                FMulOp::new_with_fast_math_flags(ctx, lhs, rhs, fastmath).get_operation()
            }
            InfixOp::Div => FDivOp::new_with_fast_math_flags(ctx, lhs, rhs, plain).get_operation(),
            InfixOp::FloorDiv => {
                let quotient = FDivOp::new_with_fast_math_flags(ctx, lhs, rhs, plain);
                let quotient = self.push(ctx, quotient.get_operation());
                let dtype = match scalar {
                    ScalarTy::Sized(Dtype::Float32) => Dtype::Float32,
                    _ => Dtype::Float64,
                };
                return Ok(self.floor(ctx, quotient, dtype));
            }
            _ => return Err(self.unsupported_operator(ctx, operator, scalar)),
        };
        Ok(self.push(ctx, op))
    }

    /// `binary` on a narrow float lane, its operands widened to `f64`:
    /// `//` floors the quotient rounded to the lane, as the VM does.
    fn narrow_float_binary(
        &mut self,
        ctx: &mut Context,
        operator: InfixOp,
        scalar: ScalarTy,
        (lhs, rhs): (Value, Value),
        fastmath: FastmathFlagsAttr,
    ) -> Result<Value> {
        if operator != InfixOp::FloorDiv {
            return self.float_binary(ctx, operator, scalar, (lhs, rhs), fastmath);
        }
        let quotient =
            FDivOp::new_with_fast_math_flags(ctx, lhs, rhs, FastmathFlagsAttr::default());
        let quotient = self.push(ctx, quotient.get_operation());
        let rounded = self.round(ctx, scalar, quotient);
        let widened = self.widen(ctx, rounded);
        Ok(self.floor(ctx, widened, Dtype::Float64))
    }

    /// A `pop` op on a float lane of `dtype`, as `pop_float_value`
    /// computes it: `rem` is `frem`, and each other op its LLVM
    /// intrinsic, whose call carries `fastmath`.
    fn float_pop(
        &mut self,
        ctx: &mut Context,
        op: PopOp,
        dtype: Dtype,
        values: Vec<Value>,
        fastmath: FastmathFlagsAttr,
    ) -> Result<Value> {
        if let (PopOp::Rem, [lhs, rhs]) = (op, values.as_slice()) {
            let rem =
                FRemOp::new_with_fast_math_flags(ctx, *lhs, *rhs, FastmathFlagsAttr::default());
            return Ok(self.push(ctx, rem.get_operation()));
        }
        let intrinsic = match op {
            PopOp::Abs => "fabs",
            PopOp::Round => "roundeven",
            PopOp::Floor => "floor",
            PopOp::Ceil => "ceil",
            PopOp::Trunc => "trunc",
            PopOp::Fma => "fma",
            PopOp::Max => "maxnum",
            PopOp::Min => "minnum",
            _ => {
                return Err(self.refuse(ctx, &format!("`pop.{}` over float lanes", op.mnemonic())));
            }
        };
        let Some(ty) = values.first().map(|value| value.get_type(ctx)) else {
            return Err(self.refuse(ctx, "of no operand"));
        };
        let name = format!("llvm.{intrinsic}.{}", self.mangle(dtype));
        Ok(self.intrinsic(ctx, &name, ty, values, fastmath))
    }

    /// A `pop` op on an integer lane, as `pop_int_value` computes it:
    /// `rem` traps on a zero divisor, `abs` wraps a signed minimum and is
    /// the identity on an unsigned lane, the rounding ops are the
    /// identity, `max` and `min` select by the lane's order, and `fma` is
    /// a wrapping `a * b + c`.
    fn int_pop(
        &mut self,
        ctx: &mut Context,
        op: PopOp,
        scalar: ScalarTy,
        values: &[Value],
    ) -> Result<Value> {
        let signed = scalar.int_shape().is_some_and(|(_, signed)| signed);
        match (op, values) {
            (PopOp::Div | PopOp::Rem, [lhs, rhs]) => self.int_division(ctx, op, scalar, *lhs, *rhs),
            (PopOp::Abs, [value]) if signed => {
                let ty = value.get_type(ctx);
                let dtype = lane_dtype(scalar);
                let name = format!("llvm.abs.{}", self.mangle(dtype));
                let poison_on_min = integer(ctx, self.rewriter, &self.loc, 1, 0);
                let fn_ty = FuncType::get(ctx, ty, vec![ty, i1(ctx)], false);
                let call = CallIntrinsicOp::new(
                    ctx,
                    StringAttr::new(name),
                    fn_ty,
                    vec![*value, poison_on_min],
                );
                Ok(self.push(ctx, call.get_operation()))
            }
            (PopOp::Abs | PopOp::Round | PopOp::Floor | PopOp::Ceil | PopOp::Trunc, [value]) => {
                Ok(*value)
            }
            (PopOp::Max | PopOp::Min, [a, b]) => {
                let predicate = match (op, signed) {
                    (PopOp::Max, true) => ICmpPredicateAttr::SGT,
                    (PopOp::Max, false) => ICmpPredicateAttr::UGT,
                    (_, true) => ICmpPredicateAttr::SLT,
                    (_, false) => ICmpPredicateAttr::ULT,
                };
                let first = self.icmp(ctx, predicate, *a, *b);
                Ok({
                    let op = SelectOp::new(ctx, first, *a, *b).get_operation();
                    self.push(ctx, op)
                })
            }
            (PopOp::Fma, [a, b, c]) => {
                let product = MulOp::new_with_overflow_flag(ctx, *a, *b, no_overflow_flags());
                let product = self.push(ctx, product.get_operation());
                let sum = AddOp::new_with_overflow_flag(ctx, product, *c, no_overflow_flags());
                Ok(self.push(ctx, sum.get_operation()))
            }
            _ => Err(self.refuse(
                ctx,
                &format!(
                    "`pop.{}` of {} operands over integer lanes",
                    op.mnemonic(),
                    values.len()
                ),
            )),
        }
    }

    /// The bitwise `and`, `or`, or `xor` of `lhs` and `rhs`.
    fn bitwise(&mut self, ctx: &mut Context, operator: InfixOp, lhs: Value, rhs: Value) -> Value {
        let op = match operator {
            InfixOp::BitAnd => AndOp::new(ctx, lhs, rhs).get_operation(),
            InfixOp::BitOr => OrOp::new(ctx, lhs, rhs).get_operation(),
            _ => XorOp::new(ctx, lhs, rhs).get_operation(),
        };
        self.push(ctx, op)
    }

    /// `llvm.floor` of `value`, whose lanes are `dtype`'s.
    fn floor(&mut self, ctx: &mut Context, value: Value, dtype: Dtype) -> Value {
        let ty = value.get_type(ctx);
        let name = format!("llvm.floor.{}", self.mangle(dtype));
        self.intrinsic(ctx, &name, ty, vec![value], FastmathFlagsAttr::default())
    }

    /// The `f64` `value` rounded to `scalar`'s narrow float lane.
    fn round(&mut self, ctx: &mut Context, scalar: ScalarTy, value: Value) -> Value {
        let lane = self.shaped(ctx, scalar.handle(ctx));
        let round = FPTruncOp::new(ctx, value, lane);
        round.set_fast_math_flags(ctx, FastmathFlagsAttr::default());
        self.push(ctx, round.get_operation())
    }

    /// A `source` lane `value` as `f64`, as the VM's `value_to_float`
    /// reads it: an integer lane converts by its signedness, and a narrow
    /// float widens exactly.
    fn float_value(&mut self, ctx: &mut Context, source: ScalarTy, value: Value) -> Result<Value> {
        let f64_ty = self.shaped(ctx, FP64Type::get(ctx).into());
        let op = match source {
            ScalarTy::Float64 => return Ok(value),
            ScalarTy::Sized(dtype) if dtype.is_narrow_float() => return Ok(self.widen(ctx, value)),
            _ => match source.int_shape() {
                Some((bits, signed)) => {
                    let wide = self.resize(ctx, value, (bits, signed), 64);
                    if signed {
                        SIToFPOp::new(ctx, wide, f64_ty).get_operation()
                    } else {
                        UIToFPOp::new_with_nneg(ctx, wide, f64_ty, false).get_operation()
                    }
                }
                None => {
                    return Err(self.refuse(ctx, &format!("from a `{}` lane", source.name())));
                }
            },
        };
        Ok(self.push(ctx, op))
    }

    /// The refusal of `operator` over `scalar` lanes.
    fn unsupported_operator(
        &self,
        ctx: &Context,
        operator: InfixOp,
        scalar: ScalarTy,
    ) -> pliron::result::Error {
        self.refuse(
            ctx,
            &format!(
                "operator `{}` on `{}` operands",
                operator.symbol(),
                scalar.name()
            ),
        )
    }
}

/// The comparison operator `predicate` orders by, and whether it names an
/// unsigned ordering whatever the lanes' signedness.
const fn ordering(predicate: CmpPredicate) -> (InfixOp, bool) {
    match predicate {
        CmpPredicate::Eq => (InfixOp::Eq, false),
        CmpPredicate::Ne => (InfixOp::Ne, false),
        CmpPredicate::Lt => (InfixOp::Lt, false),
        CmpPredicate::Le => (InfixOp::Le, false),
        CmpPredicate::Gt => (InfixOp::Gt, false),
        CmpPredicate::Ge => (InfixOp::Ge, false),
        CmpPredicate::Ult => (InfixOp::Lt, true),
        CmpPredicate::Ule => (InfixOp::Le, true),
        CmpPredicate::Ugt => (InfixOp::Gt, true),
        CmpPredicate::Uge => (InfixOp::Ge, true),
    }
}

/// The dtype of an integer `scalar` lane.
const fn lane_dtype(scalar: ScalarTy) -> Dtype {
    match scalar {
        ScalarTy::UInt => Dtype::UInt,
        ScalarTy::Sized(dtype) => dtype,
        _ => Dtype::Int,
    }
}
