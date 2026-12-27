//! The closed values the constant ops hold, read for the passes that
//! lower them: `kgen.param_constant`, `pop.global_constant`, and
//! `kgen.is_run_in_comptime_interpreter`.
//!
//! A constant's value materializes at its type by the one materializer
//! ([`materialize`]) the lowering takes an image from:
//! a scalar is the `llvm.constant` of the image's bytes
//! ([`scalar_constant`], in `lower-pop-to-llvm`), and a pointer or an
//! aggregate is the image written from interned `llvm.global` ops (in
//! `lower-global-pop-to-llvm`), each address its image holds relocated.

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::builtin::attributes::{FPDoubleAttr, FPHalfAttr, FPSingleAttr, IntegerAttr};
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::{Context, Ptr};
use pliron::irbuild::rewriter::Rewriter;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::{TypeHandle, Typed};
use pliron::utils::apfloat::{Float, Half};
use pliron::utils::apint::{APInt, bw};
use pliron::value::Value;
use pliron_llvm::ops::ConstantOp;

use mojito_ast::ast::Dtype;
use mojito_dialect::display::source;
use mojito_dialect::kgen::constant::{
    Constant, ConstantAttr, IsRunInComptimeInterpreterOp, ParamConstantOp,
};
use mojito_dialect::kgen::param::PayloadNode;
use mojito_dialect::kgen::param::value::{PayloadValue, spelled_value};
use mojito_dialect::materialize::{Image, materialize};
use mojito_dialect::mojito::constant::PayloadConstForm;
use mojito_dialect::pop::memory::GlobalConstantOp;

use super::llvm_lowering_utils::insert;
use super::type_converter::TypeConverter;
use crate::lower::{LowerTy, ScalarTy};

/// What a constant op holds.
pub enum ConstantData {
    /// A closed value.
    Value(PayloadValue),
    /// `#interp.uninitmem`: storage no value is written into.
    Uninit,
}

impl ConstantData {
    /// What the constant op `op` holds, or why the lowering takes none of
    /// it: a parameter expression or an unelaborated function instance,
    /// which elaboration leaves in no concrete program.
    /// The compiled program never runs in the compile-time interpreter, so
    /// `kgen.is_run_in_comptime_interpreter` holds false.
    pub fn of(ctx: &Context, op: Ptr<Operation>) -> Result<Self, String> {
        if Operation::is_op::<IsRunInComptimeInterpreterOp>(op, ctx) {
            return Ok(Self::Value(PayloadValue::Bool(false)));
        }
        let constant = Operation::get_op::<ParamConstantOp>(op, ctx)
            .and_then(|constant| constant.constant(ctx))
            .or_else(|| {
                Operation::get_op::<GlobalConstantOp>(op, ctx)
                    .and_then(|constant| constant.constant(ctx))
            })
            .ok_or_else(|| "which carries no value".to_string())?;
        match constant.form.as_ref().map(|form| &form.0) {
            Some(PayloadConstForm::FunctionInstance(_)) => {
                return Err(UNELABORATED_INSTANCE.to_string());
            }
            Some(PayloadConstForm::Param | PayloadConstForm::NameList(_)) => {
                return Err(PARAMETER_CONSTANT.to_string());
            }
            Some(PayloadConstForm::Value) | None => {}
        }
        let attr = match &constant.value {
            ConstantAttr::UninitMem(_) => return Ok(Self::Uninit),
            ConstantAttr::Param(attr) => attr,
        };
        let PayloadNode::Constant(value) = &attr.payload(ctx).node else {
            return Err(PARAMETER_CONSTANT.to_string());
        };
        match value {
            PayloadValue::FuncSymbol { arguments, .. } if !arguments.is_empty() => {
                Err(UNELABORATED_INSTANCE.to_string())
            }
            value => Ok(Self::Value(value.clone())),
        }
    }
}

/// Whether the constant op `op` lowers to data `lower-global-pop-to-llvm`
/// writes from a global.
///
/// That is a `pop.global_constant`'s address, or a value the native ABI
/// holds as a pointer or as its storage's address. One whose type does
/// not lower is taken there too, to be refused naming why.
pub fn lowers_to_data(
    ctx: &Context,
    converter: &TypeConverter,
    function: &str,
    op: Ptr<Operation>,
) -> bool {
    if Operation::is_op::<GlobalConstantOp>(op, ctx) {
        return true;
    }
    let result = op.deref(ctx).get_result(0).get_type(ctx);
    matches!(
        converter.lower(ctx, function, result),
        Ok(LowerTy::Aggregate { .. } | LowerTy::Scalar(ScalarTy::Ptr(_))) | Err(_)
    )
}

/// Whether `op` is a constant op ([`ConstantData::of`]).
pub fn is_constant(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<ParamConstantOp>(op, ctx)
        || Operation::is_op::<GlobalConstantOp>(op, ctx)
        || Operation::is_op::<IsRunInComptimeInterpreterOp>(op, ctx)
}

/// The image of `value` at `ty` ([`materialize`]), or why it has none.
pub fn materialized(
    ctx: &Context,
    converter: &TypeConverter,
    value: &PayloadValue,
    ty: TypeHandle,
) -> Result<Image, String> {
    materialize(ctx, converter.layout(), value, ty).map_err(|error| {
        format!(
            "whose value `{}` at `{}` has no image ({error})",
            spelled_value(ctx, value),
            source(ctx, ty)
        )
    })
}

/// `constant` as a refusal spells it.
pub fn spelled_constant(ctx: &Context, constant: &Constant) -> String {
    match &constant.value {
        ConstantAttr::Param(value) => source(ctx, value.0).to_string(),
        ConstantAttr::UninitMem(_) => "#interp.uninitmem".to_string(),
    }
}

/// The `llvm.constant` of `scalar` whose bytes are `bytes`.
///
/// It holds the lane the materializer writes: an integer of the lane's
/// width, a float of its format, or the `i1` of a `Bool`'s low bit.
pub fn scalar_constant(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    loc: &Location,
    scalar: ScalarTy,
    bytes: &[u8],
) -> Result<Value, String> {
    if bytes.len() > 16 {
        return Err(format!(
            "of a {}-byte lane, wider than 128 bits",
            bytes.len()
        ));
    }
    let mut word = [0u8; 16];
    word[..bytes.len()].copy_from_slice(bytes);
    let bits = u128::from_le_bytes(word);
    let width = match scalar {
        ScalarTy::Float64 => {
            return Ok(constant(
                ctx,
                rewriter,
                loc,
                FPDoubleAttr::from(f64::from_bits(bits as u64)),
            ));
        }
        ScalarTy::Sized(Dtype::Float32) => {
            return Ok(constant(
                ctx,
                rewriter,
                loc,
                FPSingleAttr::from(f32::from_bits(bits as u32)),
            ));
        }
        ScalarTy::Sized(Dtype::Float16) => {
            return Ok(constant(
                ctx,
                rewriter,
                loc,
                FPHalfAttr(Half::from_bits(bits & 0xffff)),
            ));
        }
        ScalarTy::Bool => 1,
        ScalarTy::Dtype => 8,
        ScalarTy::Ptr(_) => return Err("of a pointer, which is no `llvm.constant`".to_string()),
        ScalarTy::Int | ScalarTy::UInt | ScalarTy::Sized(_) => scalar
            .int_shape()
            .map(|(bits, _)| bits)
            .ok_or_else(|| format!("of a `{}` lane", scalar.name()))?,
    };
    let masked = if width >= 128 {
        bits
    } else {
        bits & ((1u128 << width) - 1)
    };
    let ty = IntegerType::get(ctx, width, Signedness::Signless);
    let attr = IntegerAttr::new(ty, APInt::from_u128(masked, bw(width as usize)));
    Ok(constant(ctx, rewriter, loc, attr))
}

/// Why a parameter expression is refused.
const PARAMETER_CONSTANT: &str = "a parameter constant, which elaboration folds";

/// Why an unelaborated function instance is refused.
const UNELABORATED_INSTANCE: &str = "an unelaborated function instance, which elaboration names";

/// The `llvm.constant` of `attr`, inserted at the rewriter's insertion
/// point.
fn constant(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    loc: &Location,
    attr: impl TypedAttrInterface,
) -> Value {
    let op = ConstantOp::new(ctx, Box::new(attr));
    insert(ctx, rewriter, op.get_operation(), loc);
    op.get_operation().deref(ctx).get_result(0)
}
