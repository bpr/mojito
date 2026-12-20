//! A scalar's truth test lowered to the `__bool__` body it stands for.
//!
//! `scalar.cast` to `Bool` is the truthiness test MIR lowering emits for a
//! numeric scalar, a numeric literal, or a `Bool`, where upstream's IR
//! generation calls the operand's `@always_inline("builtin")` `__bool__`
//! and inlines it on the spot, so `LowerLIT`'s output holds only that body.
//! This pass writes it: `SIMD.__bool__`'s `pop.cmp ne` of the operand's
//! storage (or of a `!kgen.simd` operand itself) against `Self(0)`'s, a
//! `binary ne`, and the `Bool` built from the mask (a width-one `pop.simd.reduce_or` is the mask itself); a
//! literal's test, which upstream folds at compile time, as its `const`;
//! and a `Bool`'s, whose `__bool__` returns `self`, as the value itself.
//!
//! A `Scalar[dtype]` of a symbolic `dtype` compares against `Self(0)` as
//! `SIMD.__init__(IntLiteral)` writes it, `#pop.int_literal_convert<0>` at
//! the operand's storage, a `literal.materialize` each instance folds.
//!
//! `lower-lit` runs this on each body. A literal of a symbolic value, whose
//! `IntLiteral.__bool__` is a `#pop<int_literal_cmp>` expression MIR has no
//! form for, stays for the elaborator, which runs this again on each
//! instance. Concrete verification refuses `scalar.cast`.

use super::fold::ct_const;
use super::{Const, MirBlock, MirFunction, MirInstr, Reg, fresh_register};
use mojito_ast::ast::{Dtype, InfixOp};
use mojito_common::literal::IntLiteral;
use mojito_types::ct::{CtLane, CtValue, MLIR_VALUE_FIELD, ScalarConversion};
use mojito_types::types::{SimdDtype, SimdWidth, Ty, kgen_simd_slots, kgen_simd_ty, simd_storage};

/// Lower every `scalar.cast` to `Bool` of `function`, in its regions too,
/// whose operand type is known, to the `__bool__` body it stands for.
/// Returns how many went.
pub fn lower_scalar_truth(function: &mut MirFunction) -> usize {
    let mut body = std::mem::take(&mut function.body);
    let lowered = lower_list(&mut body, function);
    function.body = body;
    lowered
}

/// What the truth test of a value of type `operand` lowers to, as
/// [`lower_scalar_truth`] writes it; `None` for a literal of a symbolic
/// value, and for a type with no one-lane storage.
#[derive(Debug, Clone, PartialEq)]
pub enum TruthLowering {
    /// A `Bool`'s test, whose `__bool__` returns `self`: a copy of the
    /// value itself.
    Itself,
    /// A literal's test, folded at compile time.
    Constant(bool),
    /// `SIMD.__bool__`: the `pop.cmp ne` of the one-lane `storage` (the
    /// operand itself when `in_storage`, else its `_mlir_value` field)
    /// against `Self(0)`, the constant `zero`, or, at a symbolic `dtype`,
    /// the literal 0 materialized at the storage
    /// ([`zero_literal`]), and the `Bool` built from the mask.
    Compare {
        storage: Ty,
        in_storage: bool,
        zero: Option<Const>,
    },
}

/// What the truth test of a value of type `operand` lowers to.
pub fn truth_lowering(operand: &Ty) -> Option<TruthLowering> {
    if operand.is_bool() {
        return Some(TruthLowering::Itself);
    }
    if let Some(literal) = literal_value(operand) {
        let CtValue::Bool(truth) = literal.folded_conversion(ScalarConversion::Bool)? else {
            return None;
        };
        return Some(TruthLowering::Constant(truth));
    }
    let in_storage = kgen_simd_slots(operand.kind()).is_some();
    let storage = if in_storage {
        operand.clone()
    } else {
        simd_storage(operand)?
    };
    let Some((dtype, SimdWidth::Known(1))) = kgen_simd_slots(storage.kind()) else {
        return None;
    };
    let zero = match dtype {
        SimdDtype::Known(dtype) => {
            let lane = CtLane::from_value(&CtValue::IntLiteral(IntLiteral::from(0)), dtype)?;
            Some(ct_const(
                CtValue::Simd {
                    dtype,
                    lanes: vec![lane],
                },
                &storage,
            )?)
        }
        SimdDtype::Expr(_) => None,
    };
    Some(TruthLowering::Compare {
        storage,
        in_storage,
        zero,
    })
}

/// The literal `Self(0)` materializes at a symbolic `dtype`.
pub fn zero_literal() -> IntLiteral {
    IntLiteral::from(0)
}

/// Lower the truth tests of `block` and of its regions.
fn lower_list(block: &mut MirBlock, function: &mut MirFunction) -> usize {
    let instructions = std::mem::take(&mut block.instrs);
    block.instrs = Vec::with_capacity(instructions.len());
    let mut lowered = 0;
    for mut instruction in instructions {
        for region in super::instruction_regions_mut(&mut instruction) {
            lowered += lower_list(region, function);
        }
        match lowered_truth(&instruction, function) {
            Some(replacement) => {
                lowered += 1;
                block.instrs.extend(instruction.replacing(replacement));
            }
            None => block.instrs.push(instruction),
        }
    }
    lowered
}

/// The instructions a truth test lowers to, or `None` for any other
/// instruction and for a test of a literal of a symbolic value.
fn lowered_truth(instruction: &MirInstr, function: &mut MirFunction) -> Option<Vec<MirInstr>> {
    let MirInstr::ScalarCast {
        dest,
        value,
        target: ScalarConversion::Bool,
    } = instruction
    else {
        return None;
    };
    let (dest, value) = (*dest, *value);
    let operand = function.reg_types.get(&value.0)?;
    let (storage, in_storage, zero) = match truth_lowering(operand)? {
        TruthLowering::Itself => {
            return Some(vec![MirInstr::CopyValue {
                dest,
                value,
                constructor: None,
            }]);
        }
        TruthLowering::Constant(truth) => {
            return Some(vec![MirInstr::Const {
                dest,
                k: Const::Bool(truth),
            }]);
        }
        TruthLowering::Compare {
            storage,
            in_storage,
            zero,
        } => (storage, in_storage, zero),
    };
    let span = function.spans.0.get(&dest.0).map(|(span, _)| span.clone());
    let mut fresh = |ty: Ty| fresh_register(function, ty, span.as_ref());
    let zero_reg = fresh(storage.clone());
    let mask = fresh(kgen_simd_ty(Dtype::Bool, 1));
    let mut lowered = Vec::with_capacity(5);
    let bits = if in_storage {
        value
    } else {
        let bits = fresh(storage.clone());
        lowered.push(MirInstr::GetField {
            dest: bits,
            base: value,
            field: MLIR_VALUE_FIELD.to_string(),
        });
        bits
    };
    if let Some(zero) = zero {
        lowered.push(MirInstr::Const {
            dest: zero_reg,
            k: zero,
        });
    } else {
        // `Self(0)` at a symbolic `dtype`: `#pop.int_literal_convert<0>`
        // at the storage, which each instance folds.
        let literal = zero_literal();
        let literal_reg = fresh(Ty::int_literal_of(&literal));
        lowered.extend([
            MirInstr::Const {
                dest: literal_reg,
                k: Const::IntLiteral(literal),
            },
            MirInstr::MaterializeLiteral {
                dest: zero_reg,
                value: literal_reg,
                target: storage,
            },
        ]);
    }
    lowered.extend([
        not_equal(mask, bits, zero_reg),
        MirInstr::MakeStruct {
            dest,
            fields: vec![mask],
        },
    ]);
    Some(lowered)
}

/// The value a numeric literal type carries, `None` for any other type and
/// for a literal of a symbolic value.
fn literal_value(ty: &Ty) -> Option<CtValue> {
    ty.int_literal_value()
        .map(|value| CtValue::IntLiteral(value.clone()))
        .or_else(|| {
            ty.float_literal_value()
                .map(|value| CtValue::FloatLiteral(value.clone()))
        })
}

/// The built-in `binary ne` of `a` and `b` into `dest`.
const fn not_equal(dest: Reg, a: Reg, b: Reg) -> MirInstr {
    MirInstr::BinOp {
        op: InfixOp::Ne,
        dest,
        a,
        b,
        resolved: None,
        raises: None,
        refined_bound: None,
        fastmath: None,
    }
}
