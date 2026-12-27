//! What an operation folds to, asked of its operands' types and constants
//! alone.
//!
//! These are the folds of upstream's `kgen`, `pop`, and `index` ops
//! (`KGENOpsFolders.cpp`, `POPOpsFolders.cpp`), which the dialects' ops
//! ([`crate::fold`]) ask.
//!
//! A fold is a constant, or the operand the result always equals. Constant
//! lanes fold by the evaluator of their operator, which the VM runs too ([`mojito_types::mlir::binary_lane`],
//! [`mojito_types::mlir::unary_lane`], [`mojito_types::mlir::cast_lane`],
//! [`mojito_types::mlir::splat_lane`]), so where the evaluator computes no
//! lane nothing folds and the run-time operation stays.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::{Dtype, InfixOp, PrefixOp};
use mojito_ast::lang_items::LangItem;
use mojito_types::ct::{CtLane, MLIR_VALUE_FIELD};
use mojito_types::mlir::{binary_lane, cast_lane, splat_lane, unary_lane};
use mojito_types::param_expr::ParamOp;

use crate::call_contract::{CalleeResults, CalleeSignature};
use crate::kgen::declared_params::DeclaredParams;
use crate::kgen::module::Callee;
use crate::kgen::param::domain::{
    LiteralKind, declared_struct, held_vector, int_literal_slot, is_bool_or_i1, is_host_scalar,
    is_struct, known, known_dtype, literal_slot, storage, vector as simd_vector,
};
use crate::kgen::param::order::same_type;
use crate::kgen::param::scalar::{
    fold_infix, fold_invert, fold_neg, host_scalar, lane_vector, vector,
};
use crate::kgen::param::value::{PayloadValue, PayloadValueField};
use crate::kgen::types::{FuncType, GeneratorType};
use crate::lit::type_decl_info::TypeDeclInfo;
use crate::lit::types::RefType;
use crate::mojito::IndexType;
use crate::mojito::slot::referent;
use crate::pop::memory::pointer_struct;
use crate::pop::types::{ArraySizeSlot, ArrayType};
use crate::type_facts::{erase_origins, held_alike};
use crate::types::{dyn_cast, isa};

/// An operand as a fold reads it: its type, and the value of the constant
/// attribute it holds.
#[derive(Debug, Clone)]
pub struct Operand<'c> {
    pub ty: TypeHandle,
    /// A value [`PayloadValue::is_folded`] admits.
    pub constant: Option<&'c PayloadValue>,
}

impl<'c> Operand<'c> {
    /// The value of the constant, when its kind is the one the type names.
    fn value(&self, ctx: &Context) -> Option<&'c PayloadValue> {
        self.constant.filter(|value| holds(ctx, self.ty, value))
    }
}

/// One of a binary operator's operands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// The constant a built-in binary `op` over two constants is.
///
/// Over two numeric literals it is the literal parameter expression it
/// stands for (`#pop<int_literal_bin>`), which the parameter folder
/// computes; over lanes, their evaluator's.
pub fn binary(
    ctx: &Context,
    op: InfixOp,
    (left, right): (&Operand, &Operand),
    dest: TypeHandle,
) -> Option<PayloadValue> {
    let (left, right) = (left.value(ctx)?, right.value(ctx)?);
    let value = if is_numeric_literal(left) && is_numeric_literal(right) {
        fold_infix(ctx, op, left, right).ok()?
    } else {
        binary_constant(op, left, right)?
    };
    held_value(ctx, value, dest)
}

/// The operand a built-in binary `op` always equals.
///
/// `pop.cmp ne m, False` (or `eq m, True`) over `bool` lanes is `m`, as
/// `arith.cmpi` folds over `i1`: the shape of upstream's `__bool__` of a
/// comparison's mask. An integer sum with zero, or difference from it, is
/// the other operand, as upstream's `pop.add` and `pop.sub` fold.
pub fn binary_operand(
    ctx: &Context,
    op: InfixOp,
    (left, right): (&Operand, &Operand),
    dest: TypeHandle,
) -> Option<Side> {
    let zero = |operand: &Operand| operand.constant.is_some_and(integer_zero);
    let side = match op {
        InfixOp::Eq | InfixOp::Ne => {
            let kept = CtLane::Bool(op == InfixOp::Eq);
            let (Dtype::Bool, width) = known(ctx, &storage(ctx, right.ty)?)? else {
                return None;
            };
            match right.constant? {
                PayloadValue::Simd { dtype, lanes }
                    if dtype.0 == Dtype::Bool
                        && usize::try_from(width) == Ok(lanes.len())
                        && lanes.iter().all(|lane| lane.lane() == kept) =>
                {
                    Side::Left
                }
                _ => return None,
            }
        }
        InfixOp::Add | InfixOp::Sub if zero(right) => Side::Left,
        InfixOp::Add if zero(left) => Side::Right,
        _ => return None,
    };
    let kept = match side {
        Side::Left => left,
        Side::Right => right,
    };
    held_alike(ctx, dest, kept.ty).then_some(side)
}

/// The value a built-in comparison `op` of one register of type `operand`
/// with itself always gives as a `dest`.
///
/// That is `False` for `lt`, `gt`, and `ne`, and `True` for `le`, `ge`, and `eq`, splat across a mask's lanes, as
/// upstream's `foldSIMDCmp` folds `cmp(x, x)`. Only an int-like operand
/// (`Int`, `UInt`, `Bool`, or an integral or `bool` vector) folds: a float
/// may be NaN.
pub fn self_comparison(
    ctx: &Context,
    op: InfixOp,
    operand: TypeHandle,
    dest: TypeHandle,
) -> Option<PayloadValue> {
    let holds = match op {
        InfixOp::Eq | InfixOp::Le | InfixOp::Ge => true,
        InfixOp::Ne | InfixOp::Lt | InfixOp::Gt => false,
        _ => return None,
    };
    let int_like = is_struct(ctx, operand, LangItem::Bool)
        || int_literal_slot(ctx, operand).is_some()
        || held_vector(ctx, operand)
            .and_then(|vector| known_dtype(ctx, &vector))
            .is_some_and(|dtype| !dtype.is_float());
    if !int_like {
        return None;
    }
    let value = if is_struct(ctx, dest, LangItem::Bool) {
        PayloadValue::Bool(holds)
    } else {
        let (Dtype::Bool, width) = known_lanes(ctx, dest)? else {
            return None;
        };
        let lanes = vec![CtLane::Bool(holds); usize::try_from(width).ok()?];
        vector(Dtype::Bool, &lanes)
    };
    held_value(ctx, value, dest)
}

/// The constant a built-in unary `op` over a constant is.
pub fn unary(
    ctx: &Context,
    op: PrefixOp,
    operand: &Operand,
    dest: TypeHandle,
) -> Option<PayloadValue> {
    let value = operand.value(ctx)?;
    let folded = match op {
        _ if !is_numeric_literal(value) => unary_constant(op, value)?,
        PrefixOp::Neg => fold_neg(value).ok()?,
        PrefixOp::Invert => fold_invert(value).ok()?,
        PrefixOp::Pos => value.clone(),
        PrefixOp::Not => return None,
    };
    held_value(ctx, folded, dest)
}

/// The constant a numeric literal materialized at `target` is.
///
/// Upstream's is `#pop.int_literal_convert` or `#pop<float_literal_convert>` at
/// the storage, the converted lane at every lane, which an `Int`, a `UInt`, or
/// a `Float64` holds as its scalar.
///
/// A `bool` lane is whether an integer literal is nonzero, and a float
/// literal converts to float lanes alone.
pub fn literal_materialize(
    ctx: &Context,
    literal: &Operand,
    target: TypeHandle,
) -> Option<PayloadValue> {
    let (op, literal) = match literal.value(ctx)? {
        PayloadValue::IntLiteral(digits) => (
            ParamOp::IntLiteralConvert,
            PayloadValue::PopIntLiteral(digits.clone()),
        ),
        PayloadValue::FloatLiteral(text) => (
            ParamOp::FloatLiteralConvert,
            PayloadValue::PopFloatLiteral(text.clone()),
        ),
        _ => return None,
    };
    let (dtype, width) = known(ctx, &storage(ctx, target)?)?;
    let value = (width > 0).then(|| lane_vector(op, &literal, dtype, width));
    held_value(ctx, value.flatten()?, target)
}

/// The constant vector of `width` lanes of `dtype` that a constant
/// `element`, a lane scalar, gives in every lane: upstream's
/// `SIMDSplatOp::fold`.
pub fn simd_splat(
    ctx: &Context,
    (dtype, width): (Dtype, i64),
    element: &Operand,
    dest: TypeHandle,
) -> Option<PayloadValue> {
    let width = usize::try_from(width).ok().filter(|width| *width > 0)?;
    let element_dtype = if is_bool_or_i1(ctx, element.ty) {
        Dtype::Bool
    } else {
        known_dtype(ctx, &storage(ctx, element.ty)?)?
    };
    let (_, lanes) = element.value(ctx)?.lanes()?;
    let [lane] = lanes.as_slice() else {
        return None;
    };
    let lane = splat_lane(element_dtype, dtype, lane.lane()).ok()?;
    let lanes = vec![CtLane::of_lane(lane); width];
    held_value(ctx, vector(dtype, &lanes), dest)
}

/// The lane at a constant `position` of a constant `vector`, upstream's
/// `SIMDExtractElementOp::fold`. A position outside the vector folds to
/// nothing, as sparse propagation may ask about a value no run reaches.
pub fn simd_extract(
    ctx: &Context,
    (vector_operand, position): (&Operand, &Operand),
    dest: TypeHandle,
) -> Option<PayloadValue> {
    let (dtype, lanes) = vector_operand.value(ctx)?.lanes()?;
    let (_, index) = position.value(ctx)?.lanes()?;
    let [CtLane::Int(index)] = index.as_slice() else {
        return None;
    };
    let lane = lanes.get(usize::try_from(*index).ok()?)?;
    held_value(ctx, vector(dtype, std::slice::from_ref(lane)), dest)
}

/// The constant a host integer cast into one integer lane of `dtype` is: it
/// wraps, as [`simd_splat`] builds it (`Int64(n)` through `SIMD`'s cast
/// initializer over a folded `n`).
pub fn simd_cast(
    ctx: &Context,
    value: &Operand,
    dtype: Dtype,
    dest: TypeHandle,
) -> Option<PayloadValue> {
    let value = value.value(ctx)?;
    if !dtype.is_integral() || !matches!(value, PayloadValue::Int(_) | PayloadValue::UInt(_)) {
        return None;
    }
    let (source, lanes) = value.lanes()?;
    let lane = cast_lane(source, dtype, lanes.first()?.lane());
    held_value(ctx, vector(dtype, &[CtLane::of_lane(lane)]), dest)
}

/// The constant a copy of a constant is, where the copy is its operand
/// ([`copy_forwards`]).
pub fn copy(ctx: &Context, value: &Operand, dest: TypeHandle) -> Option<PayloadValue> {
    held_value(ctx, value.value(ctx)?.clone(), dest)
}

/// Whether a copy or an unnamed move of a `value` into a `dest` is its
/// operand.
///
/// It is when both are typed alike by a type whose copy is the identity
/// ([`TypeDeclInfo::copy_is_identity`]), which upstream's parser loads
/// into an SSA value.
pub fn copy_forwards(
    ctx: &Context,
    (value, dest): (TypeHandle, TypeHandle),
    info: &TypeDeclInfo,
) -> bool {
    same_type(ctx, dest, value) && info.copy_is_identity(ctx, value).unwrap_or(false)
}

/// Whether an address of type `value` converted to `dest` is its operand.
///
/// `dest` is its operand's own type, as MLIR folds a cast to it, or a `!lit.ref`
/// converted from a reference to its element type (a `Pointer` or another
/// `!lit.ref`), as upstream's lowering makes them one pointer.
pub fn conversion_forwards(ctx: &Context, value: TypeHandle, dest: TypeHandle) -> bool {
    let element =
        |ty| referent(ctx, ty).or_else(|| pointer_struct(ctx, ty).map(|pointer| pointer.element));
    let one_type = |dest, value| {
        same_type(ctx, dest, value)
            || same_type(ctx, erase_origins(ctx, dest), erase_origins(ctx, value))
    };
    same_type(ctx, dest, value)
        || isa::<RefType>(ctx, dest)
            && element(dest)
                .zip(element(value))
                .is_some_and(|(dest, value)| one_type(dest, value))
}

/// Whether a reduction of a vector of type `value` into a `dest` is its
/// operand: the vector has one lane, held as the result is.
pub fn reduction_forwards(ctx: &Context, value: TypeHandle, dest: TypeHandle) -> bool {
    held_alike(ctx, dest, value) && matches!(known_lanes(ctx, value), Some((_, 1)))
}

/// The constant a struct of the type `dest` created of constant `fields` is:
/// upstream's `StructCreateOp::fold`.
///
/// - A numeric literal's value is its type's attribute, so its construction
///   (`return {}` in a builtin literal dunder, once inlined) is that
///   constant.
/// - A `SIMD` created from a constant storage is that constant.
/// - Any other struct of constants is the struct constant, when copying and
///   destroying it run no code.
pub fn struct_create(
    ctx: &Context,
    fields: &[Operand],
    dest: TypeHandle,
    info: &TypeDeclInfo,
) -> Option<PayloadValue> {
    if fields.is_empty() {
        let (_, value) = literal_slot(ctx, dest)?;
        let value = match value.get(ctx).node.as_constant()? {
            PayloadValue::PopIntLiteral(digits) => PayloadValue::IntLiteral(digits.clone()),
            PayloadValue::PopFloatLiteral(text) => PayloadValue::FloatLiteral(text.clone()),
            _ => return None,
        };
        return held_value(ctx, value, dest);
    }
    if simd_vector(ctx, dest).is_some() {
        return match fields {
            [storage] => held_value(ctx, storage.value(ctx)?.clone(), dest),
            _ => None,
        };
    }
    let name = declared_struct(ctx, dest)?.symbol.clone();
    if is_struct(ctx, dest, LangItem::Bool) || !bits_value(ctx, dest, info) {
        return None;
    }
    let names = info.field_types(ctx, dest)?;
    if names.len() != fields.len() {
        return None;
    }
    let fields = names
        .iter()
        .zip(fields)
        .map(|((name, _), operand)| {
            Some(PayloadValueField {
                name: name.clone(),
                value: operand.value(ctx)?.clone(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    held_value(ctx, PayloadValue::Struct { name, fields }, dest)
}

/// The constant the field `field` of a constant `base`, of the type `dest`, is:
/// upstream's `StructExtractOp::fold`.
///
/// A `SIMD`'s storage is its value at the storage type, a `Bool`'s its one
/// `bool` lane, and any other struct's field is a constant when copying and
/// destroying it run no code.
pub fn field_get(
    ctx: &Context,
    base: &Operand,
    field: &str,
    dest: TypeHandle,
    info: &TypeDeclInfo,
) -> Option<PayloadValue> {
    let storage = field == MLIR_VALUE_FIELD;
    let value = if storage && simd_vector(ctx, base.ty).is_some() {
        base.value(ctx)?.clone()
    } else if storage && is_struct(ctx, base.ty, LangItem::Bool) {
        let PayloadValue::Bool(value) = base.value(ctx)? else {
            return None;
        };
        vector(Dtype::Bool, &[CtLane::Bool(*value)])
    } else if bits_value(ctx, dest, info) {
        base.value(ctx)?.field(field)?.clone()
    } else {
        return None;
    };
    held_value(ctx, value, dest)
}

/// The constant the element at the closed `index` of a constant `array`, of
/// the type `dest`, is, when copying and destroying it run no code: upstream's
/// `ArrayGetOp::fold`.
pub fn array_get(
    ctx: &Context,
    array: &Operand,
    index: i64,
    dest: TypeHandle,
    info: &TypeDeclInfo,
) -> Option<PayloadValue> {
    if !bits_value(ctx, dest, info) {
        return None;
    }
    let PayloadValue::PopArray { elements, .. } = array.value(ctx)? else {
        return None;
    };
    let element = elements.get(usize::try_from(index).ok()?)?;
    held_value(ctx, element.clone(), dest)
}

/// The constant an array of the type `dest` created of constant `elements` is,
/// when copying and destroying one run no code: upstream's
/// `ArrayCreateOp::fold`.
pub fn array_create(
    ctx: &Context,
    elements: &[Operand],
    dest: TypeHandle,
    info: &TypeDeclInfo,
) -> Option<PayloadValue> {
    let element = dyn_cast::<ArrayType>(ctx, dest)?.element;
    if !bits_value(ctx, element, info) {
        return None;
    }
    let value = PayloadValue::PopArray {
        element,
        elements: elements
            .iter()
            .map(|operand| operand.value(ctx).cloned())
            .collect::<Option<_>>()?,
    };
    held_value(ctx, value, dest)
}

/// Whether a value of `ty` occupies no bytes, so a store of one writes
/// nothing (`StoreOp::canonicalize`).
///
/// It is a struct or tuple whose fields are
/// all recursively empty, or an array of none or of such elements. A type
/// whose fields are not known yet is not.
pub fn recursively_empty(ctx: &Context, ty: TypeHandle, info: &TypeDeclInfo) -> bool {
    if let Some(array) = dyn_cast::<ArrayType>(ctx, ty) {
        return matches!(array.size, ArraySizeSlot::Known(size)
            if size == 0 || recursively_empty(ctx, array.element, info));
    }
    info.struct_gep_fields(ctx, ty).is_some_and(|fields| {
        fields
            .into_iter()
            .all(|field| recursively_empty(ctx, field, info))
    })
}

/// Whether a call through a value of the function type `callee` binds its
/// operands as a direct call of the function `target` does.
///
/// The target is no method, declares no compile-time parameters or collectors,
/// and returns its result as a value, since an indirect call names no storage
/// for a `byref_result`. Its parameters, its result, and whether it raises are
/// the function type's (upstream's `verifyCallOp` agreement).
pub fn calls_directly(ctx: &Context, target: &Callee, callee: TypeHandle) -> bool {
    let contract = dyn_cast::<FuncType>(ctx, callee).and_then(|func| {
        CalleeSignature::of_value(ctx, &func).zip(CalleeResults::of_value(ctx, &func))
    });
    let results = CalleeResults::of(ctx, target.signature);
    let Some(((taken, given), results)) = contract.zip(results) else {
        return false;
    };
    let declared = &target.operands;
    let parametric = dyn_cast::<GeneratorType>(ctx, target.signature).is_some_and(|generator| {
        DeclaredParams::new(ctx, &generator)
            .arguments_params()
            .next()
            .is_some()
    });
    let regular = |signature: &CalleeSignature| {
        signature.receiver.is_none()
            && signature.collector.is_none()
            && signature.keyword_collector.is_none()
            && signature.result.is_none()
    };
    !parametric
        && regular(declared)
        && regular(&taken)
        && declared.parameters.len() == taken.parameters.len()
        && declared
            .parameters
            .iter()
            .zip(&taken.parameters)
            .all(|(own, taken)| {
                own.convention == taken.convention && same_type(ctx, own.ty, taken.ty)
            })
        && same_type(ctx, results.returned, given.returned)
        && results.returns_reference == given.returns_reference
        && results.raises == given.raises
}

/// The value a register of type `ty` holding the constant `value` is
/// defined by, when `ty` names `value`'s kind.
///
/// A `!kgen.simd` register holds its vector's constants, an `Int`, `UInt`,
/// or `Float64` lane is its host scalar, and a `Bool` placed in a one-lane
/// mask is the mask's lane.
fn held_value(ctx: &Context, value: PayloadValue, ty: TypeHandle) -> Option<PayloadValue> {
    let value = match value {
        PayloadValue::Simd { dtype, lanes } if is_host_scalar(ctx, ty) => {
            let [lane] = lanes.as_slice() else {
                return None;
            };
            host_scalar(dtype.0, &lane.lane())?
        }
        PayloadValue::Bool(value) if known_lanes(ctx, ty) == Some((Dtype::Bool, 1)) => {
            vector(Dtype::Bool, &[CtLane::Bool(value)])
        }
        value => value,
    };
    holds(ctx, ty, &value).then_some(value)
}

/// Whether `value`'s kind is the one the register type `ty` names. A
/// `!kgen.simd` register holds its vector's constants.
fn holds(ctx: &Context, ty: TypeHandle, value: &PayloadValue) -> bool {
    match value {
        PayloadValue::Int(_) => known_lanes(ctx, ty) == Some((Dtype::Int, 1)),
        PayloadValue::UInt(_) => known_lanes(ctx, ty) == Some((Dtype::UInt, 1)),
        PayloadValue::Index(_) => isa::<IndexType>(ctx, ty),
        PayloadValue::Float(_) => known_lanes(ctx, ty) == Some((Dtype::Float64, 1)),
        PayloadValue::Bool(_) => is_bool_or_i1(ctx, ty),
        PayloadValue::IntLiteral(_) => int_literal_slot(ctx, ty).is_some(),
        PayloadValue::FloatLiteral(_) => {
            matches!(literal_slot(ctx, ty), Some((LiteralKind::Float, _)))
        }
        PayloadValue::Simd { dtype, lanes } => known_lanes(ctx, ty).is_some_and(|(own, width)| {
            own == dtype.0 && usize::try_from(width) == Ok(lanes.len())
        }),
        // An instance's constant names the instance, its type the template.
        PayloadValue::Struct { .. } => declared_struct(ctx, ty).is_some(),
        PayloadValue::PopArray { element, elements } => {
            dyn_cast::<ArrayType>(ctx, ty).is_some_and(|array| {
                matches!(array.size, ArraySizeSlot::Known(size)
                    if u64::try_from(elements.len()) == Ok(size))
                    && same_type(ctx, *element, array.element)
            })
        }
        _ => false,
    }
}

/// The dtype and lane count of the vector a value of `ty` holds, when both are
/// known.
fn known_lanes(ctx: &Context, ty: TypeHandle) -> Option<(Dtype, i64)> {
    known(ctx, &held_vector(ctx, ty)?)
}

/// Whether a value of `ty` is its bits, which a constant may stand for:
/// copying and destroying it run no code.
fn bits_value(ctx: &Context, ty: TypeHandle, info: &TypeDeclInfo) -> bool {
    info.copy_runs_no_code(ctx, ty).unwrap_or(false)
        && info.drop_runs_no_code(ctx, ty).unwrap_or(false)
}

/// Whether `value` is an exact numeric literal, an `IntLiteral` or
/// `FloatLiteral`.
const fn is_numeric_literal(value: &PayloadValue) -> bool {
    matches!(
        value,
        PayloadValue::IntLiteral(_) | PayloadValue::FloatLiteral(_)
    )
}

/// The operator `op` over two constants of one lane type, by its
/// evaluator ([`mojito_types::mlir::binary_lane`]); `None` where the
/// evaluator computes no lane.
fn binary_constant(op: InfixOp, left: &PayloadValue, right: &PayloadValue) -> Option<PayloadValue> {
    let ((dtype, xs), (other, ys)) = (left.lanes()?, right.lanes()?);
    if dtype != other || xs.len() != ys.len() {
        return None;
    }
    let lanes = xs
        .iter()
        .zip(&ys)
        .map(|(a, b)| binary_lane(op, dtype, a.lane(), b.lane()).ok())
        .map(|lane| lane.map(CtLane::of_lane))
        .collect::<Option<Vec<_>>>()?;
    lanes_constant(left, dtype, &lanes)
}

/// The operator `op` over a constant of a lane type, by its evaluator
/// ([`mojito_types::mlir::unary_lane`]); `None` where the evaluator
/// computes no lane.
fn unary_constant(op: PrefixOp, value: &PayloadValue) -> Option<PayloadValue> {
    let (dtype, lanes) = value.lanes()?;
    let lanes = lanes
        .iter()
        .map(|lane| unary_lane(op, dtype, lane.lane()).ok())
        .map(|lane| lane.map(CtLane::of_lane))
        .collect::<Option<Vec<_>>>()?;
    lanes_constant(value, dtype, &lanes)
}

/// Whether `value` is an integer zero: every lane of it the integer `0`.
fn integer_zero(value: &PayloadValue) -> bool {
    value.lanes().is_some_and(|(_, lanes)| {
        !lanes.is_empty() && lanes.iter().all(|lane| *lane == CtLane::Int(0))
    })
}

/// The constant `lanes` computed over operands shaped as `operand` is: a
/// vector of them, its dtype `dtype` or, for a comparison's `bool` lanes,
/// `bool`, or the host scalar of `operand`'s kind holding the one lane, a
/// comparison's a `Bool`.
fn lanes_constant(operand: &PayloadValue, dtype: Dtype, lanes: &[CtLane]) -> Option<PayloadValue> {
    let dtype = match lanes.first() {
        Some(CtLane::Bool(_)) => Dtype::Bool,
        _ => dtype,
    };
    if matches!(operand, PayloadValue::Simd { .. }) {
        return Some(vector(dtype, lanes));
    }
    Some(match (operand, lanes) {
        (_, [CtLane::Bool(lane)]) => PayloadValue::Bool(*lane),
        (PayloadValue::Int(_), [CtLane::Int(lane)]) => PayloadValue::Int(*lane as i64),
        (PayloadValue::Index(_), [CtLane::Int(lane)]) => PayloadValue::Index(*lane as i64),
        (PayloadValue::UInt(_), [CtLane::Int(lane)]) => PayloadValue::UInt(*lane as u64),
        (PayloadValue::Float(_), [CtLane::Float(bits)]) => PayloadValue::Float(*bits),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use mojito_types::types::{Ty, kgen_simd_ty, storage_ty};

    use super::*;
    use crate::types::import_type;

    fn extracted(position: i64) -> Option<PayloadValue> {
        let lanes = [5, 6, 7, 8].map(CtLane::Int);
        let constant = vector(Dtype::Int32, &lanes);
        let position = PayloadValue::Int(position);
        let ctx = &Context::new();
        let handle = |ty: &Ty| import_type(ctx, ty).expect("a vector's type imports");
        let operand = |ty: &Ty, constant| Operand {
            ty: handle(ty),
            constant: Some(constant),
        };
        simd_extract(
            ctx,
            (
                &operand(&kgen_simd_ty(Dtype::Int32, 4), &constant),
                &operand(&storage_ty(&Ty::int()), &position),
            ),
            handle(&kgen_simd_ty(Dtype::Int32, 1)),
        )
    }

    #[test]
    fn a_constant_position_picks_its_lane() {
        let lane = vector(Dtype::Int32, &[CtLane::Int(7)]);
        assert_eq!(extracted(2), Some(lane));
    }

    #[test]
    fn a_position_outside_the_vector_does_not_fold() {
        assert_eq!(extracted(4), None);
        assert_eq!(extracted(-1), None);
    }
}
