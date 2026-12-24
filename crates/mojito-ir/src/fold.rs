//! What an operation folds to, asked of its operands' types and constants
//! alone.
//!
//! These are the folds of upstream's `kgen`, `pop`, and `index` ops
//! (`KGENOpsFolders.cpp`, `POPOpsFolders.cpp`), which the dialects' ops
//! (`mojito_dialect::fold`) ask.
//!
//! A fold is a constant, or the operand the result always equals. Constant
//! lanes fold by the evaluator the core table names for an operator, which
//! the VM runs too ([`mojito_types::mlir::binary_lane`],
//! [`mojito_types::mlir::unary_lane`], [`mojito_types::mlir::cast_lane`],
//! [`mojito_types::mlir::splat_lane`]), so where the evaluator computes no
//! lane nothing folds and the run-time operation stays.

use std::collections::HashMap;

use mojito_ast::ast::{Dtype, InfixOp, PrefixOp};
use mojito_types::ct::{CtLane, CtValue, MLIR_VALUE_FIELD};
use mojito_types::mlir::{binary_lane, cast_lane, splat_lane, unary_lane};
use mojito_types::origin::RefTy;
use mojito_types::param_expr::ParamOp;
use mojito_types::param_expr::fold::{fold_infix, fold_invert, fold_literal_convert, fold_neg};
use mojito_types::types::{
    ArraySize, SimdDtype, SimdWidth, Ty, TyKind, erase_origins, has_host_scalar_value, held_alike,
    kgen_simd_slots, lane_scalar_slots, scalar_simd_dtype, simd_shape, storage_simd, storage_ty,
    storage_value_ty,
};

use crate::value::{Const, Reg};
use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::Declarations;

/// An operand as a fold reads it: its type, and the constant it holds.
#[derive(Debug, Clone)]
pub struct Operand<'a> {
    pub ty: &'a Ty,
    /// A constant [`Const::is_folded`] admits.
    pub constant: Option<Const>,
}

impl<'a> Operand<'a> {
    /// The operand in register `reg`, whose constant `constant` gives;
    /// `None` for an untyped one.
    pub fn of(
        reg: Reg,
        constant: impl Fn(Reg) -> Option<Const>,
        reg_types: &'a HashMap<u32, Ty>,
    ) -> Option<Self> {
        Some(Self {
            ty: reg_types.get(&reg.0)?,
            constant: constant(reg),
        })
    }

    /// The value of the constant, when its kind is the one the type names.
    fn value(&self) -> Option<CtValue> {
        const_ct_value(self.constant.as_ref()?, self.ty)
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
pub fn binary(op: InfixOp, left: &Operand, right: &Operand, dest: &Ty) -> Option<Const> {
    let (left, right) = (left.value()?, right.value()?);
    let value = if is_numeric_literal(&left) && is_numeric_literal(&right) {
        fold_infix(op, &left, &right).ok()?
    } else {
        binary_constant(op, &left, &right)?
    };
    ct_const(value, dest)
}

/// The operand a built-in binary `op` always equals.
///
/// `pop.cmp ne m, False` (or `eq m, True`) over `bool` lanes is `m`, as
/// `arith.cmpi` folds over `i1`: the shape of upstream's `__bool__` of a
/// comparison's mask. An integer sum with zero, or difference from it, is
/// the other operand, as upstream's `pop.add` and `pop.sub` fold.
pub fn binary_operand(op: InfixOp, left: &Operand, right: &Operand, dest: &Ty) -> Option<Side> {
    let zero = |operand: &Operand| operand.constant.as_ref().is_some_and(integer_zero);
    let side = match op {
        InfixOp::Eq | InfixOp::Ne => {
            let kept = CtLane::Bool(op == InfixOp::Eq);
            let (SimdDtype::Known(Dtype::Bool), SimdWidth::Known(width)) =
                kgen_simd_slots(right.ty.kind())?
            else {
                return None;
            };
            match right.constant.as_ref()? {
                Const::Value(CtValue::Simd {
                    dtype: Dtype::Bool,
                    lanes,
                }) if usize::try_from(width) == Ok(lanes.len())
                    && lanes.iter().all(|lane| *lane == kept) =>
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
    held_alike(dest, kept.ty).then_some(side)
}

/// The value a built-in comparison `op` of one register of type `operand`
/// with itself always gives as a `dest`.
///
/// That is `False` for `lt`, `gt`, and `ne`, and `True` for `le`, `ge`, and `eq`, splat across a mask's lanes, as
/// upstream's `foldSIMDCmp` folds `cmp(x, x)`. Only an int-like operand
/// (`Int`, `UInt`, `Bool`, or an integral or `bool` vector) folds: a float
/// may be NaN.
pub fn self_comparison(op: InfixOp, operand: &Ty, dest: &Ty) -> Option<Const> {
    let (operand, dest) = (&storage_value_ty(operand), &storage_value_ty(dest));
    let holds = match op {
        InfixOp::Eq | InfixOp::Le | InfixOp::Ge => true,
        InfixOp::Ne | InfixOp::Lt | InfixOp::Gt => false,
        _ => return None,
    };
    let int_like = operand.is_bool()
        || operand.kind().is_int_literal()
        || operand
            .as_simd()
            .and_then(|(dtype, _)| dtype.known())
            .is_some_and(|dtype| !dtype.is_float());
    if !int_like {
        return None;
    }
    let value = match dest.kind() {
        kind if kind.is_bool() => CtValue::Bool(holds),
        kind if let Some((Dtype::Bool, width)) = kind.known_simd() => CtValue::Simd {
            dtype: Dtype::Bool,
            lanes: vec![CtLane::Bool(holds); usize::try_from(width).ok()?],
        },
        _ => return None,
    };
    ct_const(value, dest)
}

/// The constant a built-in unary `op` over a constant is.
pub fn unary(op: PrefixOp, operand: &Operand, dest: &Ty) -> Option<Const> {
    let value = operand.value()?;
    let folded = match op {
        _ if !is_numeric_literal(&value) => unary_constant(op, &value)?,
        PrefixOp::Neg => fold_neg(&value).ok()?,
        PrefixOp::Invert => fold_invert(&value).ok()?,
        PrefixOp::Pos => value,
        PrefixOp::Not => return None,
    };
    ct_const(folded, dest)
}

/// The constant a numeric literal materialized at `target` is: the lane the
/// VM materializes (`CtValue::materialize_as`) of an `Int`, a `UInt`, a
/// `Float64`, or a one-lane SIMD type.
///
/// At a vector it is upstream's `#pop.int_literal_convert` at the vector's
/// storage: the converted lane at every lane, a `bool` lane whether the
/// literal is nonzero.
pub fn literal_materialize(literal: &Operand, target: &Ty, dest: &Ty) -> Option<Const> {
    let literal = literal.value()?;
    let storage = storage_simd(target)?;
    if simd_shape(storage.kind()).is_some_and(|(_, width)| width > 1) {
        let (op, literal) = match literal {
            CtValue::IntLiteral(value) => {
                (ParamOp::IntLiteralConvert, CtValue::PopIntLiteral(value))
            }
            CtValue::FloatLiteral(value) => (
                ParamOp::FloatLiteralConvert,
                CtValue::PopFloatLiteral(value),
            ),
            _ => return None,
        };
        return ct_const(fold_literal_convert(op, target, &literal).ok()?, dest);
    }
    let materializes = storage.is_int()
        || storage.is_uint()
        || storage.is_float64()
        || scalar_simd_dtype(storage.kind()).is_some();
    if !materializes || !is_numeric_literal(&literal) {
        return None;
    }
    ct_const(literal.materialize_as(&storage)?, dest)
}

/// The constant vector of `width` lanes of `dtype` made of constant
/// `elements`: one in every lane (upstream's `pop.simd.splat`), or one per
/// lane, each a lane scalar of the dtype.
pub fn simd_make<'a>(
    (dtype, width): (Dtype, i64),
    elements: impl ExactSizeIterator<Item = Option<Operand<'a>>>,
    dest: &Ty,
) -> Option<Const> {
    let width = usize::try_from(width).ok().filter(|width| *width > 0)?;
    if elements.len() != 1 && elements.len() != width {
        return None;
    }
    let lanes = elements
        .map(|element| {
            let element = element?;
            let (element_dtype, _) = lane_scalar_slots(element.ty.kind())?;
            let (_, lanes) = constant_lanes(&element.value()?)?;
            let [lane] = lanes.as_slice() else {
                return None;
            };
            splat_lane(element_dtype.known()?, dtype, lane.lane())
                .ok()
                .map(CtLane::of_lane)
        })
        .collect::<Option<Vec<_>>>()?;
    let lanes = match lanes.as_slice() {
        [lane] => vec![lane.clone(); width],
        _ => lanes,
    };
    ct_const(CtValue::Simd { dtype, lanes }, dest)
}

/// The lane at a constant `position` of a constant `vector`, upstream's
/// `SIMDExtractElementOp::fold`. A position outside the vector folds to
/// nothing, as sparse propagation may ask about a value no run reaches.
pub fn simd_extract(vector: &Operand, position: &Operand, dest: &Ty) -> Option<Const> {
    let (dtype, lanes) = constant_lanes(&vector.value()?)?;
    let (_, index) = constant_lanes(&position.value()?)?;
    let [CtLane::Int(index)] = index.as_slice() else {
        return None;
    };
    let lane = lanes.get(usize::try_from(*index).ok()?)?.clone();
    ct_const(
        CtValue::Simd {
            dtype,
            lanes: vec![lane],
        },
        dest,
    )
}

/// The constant a host integer cast into one integer lane of `dtype` is: it
/// wraps, as [`simd_make`] builds it (`Int64(n)` through `SIMD`'s cast
/// initializer over a folded `n`).
pub fn simd_cast(value: &Operand, dtype: Dtype, dest: &Ty) -> Option<Const> {
    if !dtype.is_integral() {
        return None;
    }
    let value = value.value()?;
    if !matches!(value, CtValue::Int(_) | CtValue::UInt(_)) {
        return None;
    }
    let (source, lane) = CtLane::of_scalar(&value)?;
    let lane = CtLane::of_lane(cast_lane(source, dtype, lane.lane()));
    ct_const(
        CtValue::Simd {
            dtype,
            lanes: vec![lane],
        },
        dest,
    )
}

/// The constant a copy of a constant is, when the copy is its operand
/// ([`copy_forwards`]).
pub fn copy(value: &Operand, dest: &Ty, declarations: &Declarations) -> Option<Const> {
    copy_forwards(value.ty, dest, declarations)
        .then(|| ct_const(value.value()?, dest))
        .flatten()
}

/// Whether a copy or an unnamed move of a `value` into a `dest` is its
/// operand.
///
/// It is when both are typed alike by a type whose copy is the identity
/// ([`Declarations::copy_is_identity`]), which upstream's parser loads
/// into an SSA value.
pub fn copy_forwards(value: &Ty, dest: &Ty, declarations: &Declarations) -> bool {
    dest == value && declarations.copy_is_identity(value)
}

/// Whether an address of type `value` converted to `dest` is its operand.
///
/// `dest` is its operand's own type, as MLIR folds a cast to it, or a `!lit.ref`
/// converted from a reference to its element type (a `Pointer` or another
/// `!lit.ref`), as upstream's lowering makes them one pointer.
pub fn conversion_forwards(value: &Ty, dest: &Ty) -> bool {
    let address_element = |ty: &Ty| match ty.kind() {
        TyKind::Ref(RefTy { referent, .. }) => Some(erase_origins(referent)),
        pointer => pointer
            .pointer_layout()
            .map(|(element, _)| erase_origins(element)),
    };
    dest == value
        || matches!(dest.kind(), TyKind::Ref(_)) && address_element(dest) == address_element(value)
}

/// Whether a reduction of a vector of type `value` into a `dest` is its
/// operand: the vector has one lane, held as the result is.
pub fn reduction_forwards(value: &Ty, dest: &Ty) -> bool {
    held_alike(dest, value)
        && matches!(
            kgen_simd_slots(storage_ty(value).kind()),
            Some((SimdDtype::Known(_), SimdWidth::Known(1)))
        )
}

/// Which case a select on the constant `condition` picks: whether the first.
pub const fn select_condition(condition: &Const) -> Option<bool> {
    match condition {
        Const::Bool(condition) => Some(*condition),
        Const::Value(CtValue::Simd {
            dtype: Dtype::Bool,
            lanes,
        }) => match lanes.as_slice() {
            [CtLane::Bool(condition)] => Some(*condition),
            _ => None,
        },
        _ => None,
    }
}

/// The constant a struct created of `fields` is: upstream's
/// `StructCreateOp::fold`.
///
/// - A numeric literal's value is its type's attribute, so its construction
///   (`return {}` in a builtin literal dunder, once inlined) is that
///   constant.
/// - A `SIMD` created from a constant storage is that constant.
/// - Any other struct of constants is the struct constant, when copying and
///   destroying it run no code.
pub fn struct_create<'a>(
    mut fields: impl ExactSizeIterator<Item = Option<Operand<'a>>>,
    dest: &Ty,
    declarations: &Declarations,
) -> Option<Const> {
    if fields.len() == 0 {
        let value = dest
            .int_literal_value()
            .map(|value| CtValue::IntLiteral(value.clone()))
            .or_else(|| {
                dest.float_literal_value()
                    .map(|value| CtValue::FloatLiteral(value.clone()))
            })?;
        return ct_const(value, dest);
    }
    if dest.is_simd() {
        return match fields.len() {
            1 => ct_const(fields.next()??.value()?, dest),
            _ => None,
        };
    }
    let (name, _) = dest.kind().as_non_simd_struct()?;
    if dest.is_bool() || !bits_value(dest, declarations) {
        return None;
    }
    let names = declarations.field_types(dest)?;
    if names.len() != fields.len() {
        return None;
    }
    let fields = names
        .iter()
        .zip(fields)
        .map(|((field, _), operand)| Some((field.clone(), operand?.value()?)))
        .collect::<Option<Vec<_>>>()?;
    ct_const(
        CtValue::Struct {
            name: name.clone(),
            fields,
        },
        dest,
    )
}

/// The constant the field `field` of a constant `base` is: upstream's
/// `StructExtractOp::fold`.
///
/// A `SIMD`'s storage is its value at the storage type, a `Bool`'s its one
/// `bool` lane, and any other struct's field is a constant when copying and
/// destroying it run no code.
pub fn field_get(
    base: &Operand,
    field: &str,
    dest: &Ty,
    declarations: &Declarations,
) -> Option<Const> {
    let storage = field == MLIR_VALUE_FIELD;
    let value = if storage && base.ty.is_simd() {
        base.value()?
    } else if storage && base.ty.is_bool() {
        let CtValue::Bool(value) = base.value()? else {
            return None;
        };
        CtValue::Simd {
            dtype: Dtype::Bool,
            lanes: vec![CtLane::Bool(value)],
        }
    } else if bits_value(dest, declarations) {
        let CtValue::Struct { fields, .. } = base.value()? else {
            return None;
        };
        fields.into_iter().find(|(name, _)| name == field)?.1
    } else {
        return None;
    };
    ct_const(value, dest)
}

/// The constant the element at the closed `index` of a constant `array` is,
/// when copying and destroying it run no code: upstream's
/// `ArrayGetOp::fold`.
pub fn array_get(
    array: &Operand,
    index: &Const,
    dest: &Ty,
    declarations: &Declarations,
) -> Option<Const> {
    if !bits_value(dest, declarations) {
        return None;
    }
    let CtValue::PopArray { elements, .. } = array.value()? else {
        return None;
    };
    let index = usize::try_from(index.index_attribute()?).ok()?;
    ct_const(elements.into_iter().nth(index)?, dest)
}

/// The constant an array created of constant `elements` is, when copying
/// and destroying one run no code: upstream's `ArrayCreateOp::fold`.
pub fn array_create<'a>(
    elements: impl Iterator<Item = Option<Operand<'a>>>,
    dest: &Ty,
    declarations: &Declarations,
) -> Option<Const> {
    let TyKind::PopArray { element, .. } = dest.kind() else {
        return None;
    };
    if !bits_value(element, declarations) {
        return None;
    }
    let elements = elements
        .map(|operand| operand?.value())
        .collect::<Option<Vec<_>>>()?;
    ct_const(
        CtValue::PopArray {
            element: element.clone(),
            elements,
        },
        dest,
    )
}

/// Whether the compile-time condition `condition` is the constant `True`,
/// so a `kgen.param.assert` of it goes (`ParamAssertOp::canonicalize`).
pub fn is_true(condition: &Const) -> bool {
    match condition {
        Const::Bool(condition) => *condition,
        Const::Param(condition) => condition.as_bool() == Some(true),
        _ => false,
    }
}

/// Whether a value of `ty` occupies no bytes, so a store of one writes
/// nothing (`StoreOp::canonicalize`).
///
/// It is a struct or tuple whose fields are
/// all recursively empty, or an array of none or of such elements. A type
/// whose fields are not known yet is not.
pub fn recursively_empty(ty: &Ty, declarations: &Declarations) -> bool {
    match ty.kind() {
        TyKind::PopArray {
            size: ArraySize::Known(size),
            element,
        } => *size == 0 || recursively_empty(element, declarations),
        TyKind::PopArray { .. } => false,
        _ => declarations.struct_gep_fields(ty).is_some_and(|fields| {
            fields
                .iter()
                .all(|field| recursively_empty(field, declarations))
        }),
    }
}

/// Whether a call through a value of the function type `callee` binds its
/// operands as a direct call of `declaration` does after its `leading`
/// parameters, a closure's captures.
///
/// The target is no method and declares no compile-time parameters or
/// collectors, and the rest of its parameters, its result, and its error
/// are the function type's (upstream's `verifyCallOp` agreement).
pub fn calls_directly(declaration: &FunctionDeclaration, callee: &Ty, leading: usize) -> bool {
    callee.as_func().is_some_and(|contract| {
        !declaration.has_receiver
            && declaration.argument_binders().next().is_none()
            && declaration.variadic.is_none()
            && declaration.kw_variadic.is_none()
            && declaration.value_types().get(leading..) == Some(contract.params.as_slice())
            && declaration.param_conventions.get(leading..) == Some(contract.conventions.as_slice())
            && contract.ret == declaration.ret_ty
            && contract.ref_return.is_some() == declaration.returns_reference
            && contract.raises == declaration.raises
    })
}

/// The constant a register of type `ty` holding the scalar `value` is
/// defined by, when `ty` names `value`'s kind. A `!kgen.simd` register
/// holds its vector's constants, an `Int`, `UInt`, or `Float64` lane is its
/// host scalar, and a `Bool` placed in a one-lane mask is the mask's lane.
pub(crate) fn ct_const(value: CtValue, ty: &Ty) -> Option<Const> {
    let ty = &storage_value_ty(ty);
    let value = match value {
        value @ CtValue::Simd { .. } if has_host_scalar_value(ty.kind()) => {
            value.materialize_as(ty)?
        }
        CtValue::Bool(value) if ty.kind().known_simd() == Some((Dtype::Bool, 1)) => CtValue::Simd {
            dtype: Dtype::Bool,
            lanes: vec![CtLane::Bool(value)],
        },
        value => value,
    };
    match (value, ty.kind()) {
        (CtValue::Int(value), kind) if kind.is_int() => Some(Const::Int(value)),
        (CtValue::Float(bits), kind) if kind.is_float64() => {
            Some(Const::Float(f64::from_bits(bits)))
        }
        (CtValue::Bool(value), kind) if kind.is_bool() || matches!(kind, TyKind::I1) => {
            Some(Const::Bool(value))
        }
        (CtValue::IntLiteral(value), kind) if kind.is_int_literal() => {
            Some(Const::IntLiteral(value))
        }
        (CtValue::FloatLiteral(value), kind) if kind.is_float_literal() => {
            Some(Const::FloatLiteral(value))
        }
        (value @ (CtValue::UInt(_) | CtValue::Index(_) | CtValue::Simd { .. }), _) => {
            let constant = Const::Value(value);
            const_ct_value(&constant, ty).is_some().then_some(constant)
        }
        (value, kind) if aggregate_value(&value, kind) => Some(Const::Value(value)),
        _ => None,
    }
}

/// The scalar `constant` denotes in a register of type `ty`, when its kind
/// is the one `ty` names. A `!kgen.simd` register holds its vector's
/// constants.
fn const_ct_value(constant: &Const, ty: &Ty) -> Option<CtValue> {
    let ty = &storage_value_ty(ty);
    match (constant, ty.kind()) {
        (Const::Int(value), kind) if kind.is_int() => Some(CtValue::Int(*value)),
        (Const::Float(value), kind) if kind.is_float64() => Some(CtValue::Float(value.to_bits())),
        (Const::Bool(value), kind) if kind.is_bool() || matches!(kind, TyKind::I1) => {
            Some(CtValue::Bool(*value))
        }
        (Const::IntLiteral(value), kind) if kind.is_int_literal() => {
            Some(CtValue::IntLiteral(value.clone()))
        }
        (Const::FloatLiteral(value), kind) if kind.is_float_literal() => {
            Some(CtValue::FloatLiteral(value.clone()))
        }
        (Const::Value(value @ CtValue::UInt(_)), kind) if kind.is_uint() => Some(value.clone()),
        (Const::Value(value @ CtValue::Index(_)), TyKind::Index) => Some(value.clone()),
        (Const::Value(value @ CtValue::Simd { dtype, lanes }), kind)
            if let Some((own, width)) = kind.known_simd()
                && own == *dtype
                && usize::try_from(width) == Ok(lanes.len()) =>
        {
            Some(value.clone())
        }
        (Const::Value(value), kind) if aggregate_value(value, kind) => Some(value.clone()),
        _ => None,
    }
}

/// A constant of a lane type as its dtype and lanes: a vector's own, or
/// the one lane of a host `Int`, `UInt`, `index`, `Float64`, or `Bool`.
fn constant_lanes(value: &CtValue) -> Option<(Dtype, Vec<CtLane>)> {
    match value {
        CtValue::Simd { dtype, lanes } => Some((*dtype, lanes.clone())),
        CtValue::Index(n) => Some((Dtype::Int, vec![CtLane::Int((*n).into())])),
        scalar => CtLane::of_scalar(scalar).map(|(dtype, lane)| (dtype, vec![lane])),
    }
}

/// Whether a value of `ty` is its bits, which a constant may stand for:
/// copying and destroying it run no code.
fn bits_value(ty: &Ty, declarations: &Declarations) -> bool {
    declarations.copy_runs_no_code(ty) && declarations.drop_runs_no_code(ty)
}

/// Whether `value` is an exact numeric literal, an `IntLiteral` or
/// `FloatLiteral`.
const fn is_numeric_literal(value: &CtValue) -> bool {
    matches!(value, CtValue::IntLiteral(_) | CtValue::FloatLiteral(_))
}

/// Whether `value` is a constant aggregate of the type `kind`: a
/// `#pop.array` of a `!pop.array`, or a struct constant of a struct (an
/// instance's constant names the instance, its type the template).
fn aggregate_value(value: &CtValue, kind: &TyKind) -> bool {
    match (value, kind) {
        (
            CtValue::PopArray { element, elements },
            TyKind::PopArray {
                size: ArraySize::Known(size),
                element: own,
            },
        ) => element == own && u64::try_from(elements.len()) == Ok(*size),
        (CtValue::Struct { .. }, kind) => kind.as_non_simd_struct().is_some(),
        _ => false,
    }
}

/// The `binary` op `op` over two constants of one lane type, by its
/// evaluator ([`mojito_types::mlir::binary_lane`]); `None` where the
/// evaluator computes no lane.
fn binary_constant(op: InfixOp, left: &CtValue, right: &CtValue) -> Option<CtValue> {
    let ((dtype, xs), (other, ys)) = (constant_lanes(left)?, constant_lanes(right)?);
    if dtype != other || xs.len() != ys.len() {
        return None;
    }
    let lanes = xs
        .iter()
        .zip(&ys)
        .map(|(a, b)| binary_lane(op, dtype, a.lane(), b.lane()).ok())
        .map(|lane| lane.map(CtLane::of_lane))
        .collect::<Option<Vec<_>>>()?;
    lanes_constant(left, dtype, lanes)
}

/// The `unary` op `op` over a constant of a lane type, by its evaluator
/// ([`mojito_types::mlir::unary_lane`]); `None` where the evaluator
/// computes no lane.
fn unary_constant(op: PrefixOp, value: &CtValue) -> Option<CtValue> {
    let (dtype, lanes) = constant_lanes(value)?;
    let lanes = lanes
        .iter()
        .map(|lane| unary_lane(op, dtype, lane.lane()).ok())
        .map(|lane| lane.map(CtLane::of_lane))
        .collect::<Option<Vec<_>>>()?;
    lanes_constant(value, dtype, lanes)
}

/// Whether `k` is an integer zero: every lane of it the integer `0`.
fn integer_zero(k: &Const) -> bool {
    match k {
        Const::Int(value) => *value == 0,
        Const::Value(value) => constant_lanes(value).is_some_and(|(_, lanes)| {
            !lanes.is_empty() && lanes.iter().all(|lane| *lane == CtLane::Int(0))
        }),
        _ => false,
    }
}

/// The constant `lanes` computed over operands shaped as `operand` is: a
/// vector of them, its dtype `dtype` or, for a comparison's `bool` lanes,
/// `bool`, or the host scalar of `operand`'s kind holding the one lane, a
/// comparison's a `Bool`.
fn lanes_constant(operand: &CtValue, dtype: Dtype, lanes: Vec<CtLane>) -> Option<CtValue> {
    let dtype = match lanes.first() {
        Some(CtLane::Bool(_)) => Dtype::Bool,
        _ => dtype,
    };
    if matches!(operand, CtValue::Simd { .. }) {
        return Some(CtValue::Simd { dtype, lanes });
    }
    Some(match (operand, lanes.as_slice()) {
        (_, [CtLane::Bool(lane)]) => CtValue::Bool(*lane),
        (CtValue::Int(_), [CtLane::Int(lane)]) => CtValue::Int(*lane as i64),
        (CtValue::Index(_), [CtLane::Int(lane)]) => CtValue::Index(*lane as i64),
        (CtValue::UInt(_), [CtLane::Int(lane)]) => CtValue::UInt(*lane as u64),
        (CtValue::Float(_), [CtLane::Float(bits)]) => CtValue::Float(*bits),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use mojito_types::types::{kgen_simd_ty, storage_ty};

    use super::*;

    fn extracted(position: i64) -> Option<Const> {
        let lanes = [5, 6, 7, 8].map(CtLane::Int).to_vec();
        let vector = Const::Value(CtValue::Simd {
            dtype: Dtype::Int32,
            lanes,
        });
        let position = Const::Int(position);
        simd_extract(
            &Operand {
                ty: &kgen_simd_ty(Dtype::Int32, 4),
                constant: Some(vector),
            },
            &Operand {
                ty: &storage_ty(&Ty::int()),
                constant: Some(position),
            },
            &kgen_simd_ty(Dtype::Int32, 1),
        )
    }

    #[test]
    fn a_constant_position_picks_its_lane() {
        let lane = Const::Value(CtValue::Simd {
            dtype: Dtype::Int32,
            lanes: vec![CtLane::Int(7)],
        });
        assert_eq!(extracted(2), Some(lane));
    }

    #[test]
    fn a_position_outside_the_vector_does_not_fold() {
        assert_eq!(extracted(4), None);
        assert_eq!(extracted(-1), None);
    }
}
