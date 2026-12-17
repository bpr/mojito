//! What each op a later pass converts reads of an operand's type.
//!
//! A conversion gives a value to readers a later pass converts through a
//! cast back to the type they read it at
//! ([`replace_uses`](super::llvm_lowering_utils::replace_uses)). A reader
//! whose lowering asks less of the type than the cast keeps reads the value
//! itself, so no cast is written ([`reads_uncast`]).
//!
//! Upstream's passes write each such cast. An MLIR op is an allocation of
//! its own, where Pliron keeps every op of a context in one arena, which
//! doubles as it fills and never shrinks, so a cast no reader needs sets the
//! lowering's peak.

use pliron::context::{Context, Ptr};
use pliron::op::op_impls;
use pliron::operation::Operation;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_dialect::hlcf::interfaces::{ControlFlowNode, ControlFlowTerminator};

use super::lower_pop_to_llvm::Form;
use super::type_converter::{TypeConverter, is_llvm_type};
use crate::lower::LowerTy;

/// Whether `reader`, an op yet to convert, may read `source` where it reads
/// `old`, of type `ty`, which `source` is the value of at another type.
///
/// An aggregate is always read at its type, its storage's layout.
pub fn reads_uncast(
    ctx: &Context,
    converter: &TypeConverter,
    reader: Ptr<Operation>,
    (old, ty): (Value, TypeHandle),
    source: Value,
) -> bool {
    let operands: Vec<Value> = reader.deref(ctx).operands().collect();
    let read = operands
        .iter()
        .enumerate()
        .filter(|(_, operand)| **operand == old)
        .map(|(index, _)| OperandRead::of(ctx, reader, index))
        .max()
        .unwrap_or(OperandRead::Type);
    if read == OperandRead::Type {
        return false;
    }
    let lowered = |ty| converter.lower(ctx, "", ty).ok();
    let source_ty = source.get_type(ctx);
    match (lowered(ty), read) {
        (None | Some(LowerTy::Aggregate { .. }), _) => false,
        (_, OperandRead::LlvmType) => true,
        (Some(LowerTy::Scalar(scalar)), _) if !is_llvm_type(ctx, source_ty) => {
            matches!(lowered(source_ty), Some(LowerTy::Scalar(source)) if source == scalar)
        }
        _ => false,
    }
}

/// How much of an operand's type an op's lowering reads, from least to
/// most.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum OperandRead {
    /// The LLVM type it converts to alone.
    LlvmType,
    /// The scalar the native ABI holds it as, its signedness included.
    Scalar,
    /// The type itself.
    Type,
}

impl OperandRead {
    /// How `reader` reads operand `index`.
    fn of(ctx: &Context, reader: Ptr<Operation>, index: usize) -> Self {
        if let Some(form) = Form::of(ctx, reader) {
            return Self::of_form(form, index);
        }
        let op = Operation::get_op_dyn(reader, ctx);
        if op_impls::<dyn ControlFlowNode>(op.as_ref())
            || op_impls::<dyn ControlFlowTerminator>(op.as_ref())
        {
            return Self::LlvmType;
        }
        Self::Type
    }

    /// How `lower-pop-to-llvm` reads operand `index` of an op of `form`.
    const fn of_form(form: Form, index: usize) -> Self {
        match (form, index) {
            (
                Form::Load
                | Form::LifetimeMarker
                | Form::Retype
                | Form::PointerToIndex
                | Form::StringSize
                | Form::StringAddress
                | Form::Identity
                | Form::Select
                | Form::Not,
                _,
            )
            | (Form::Store | Form::Offset | Form::ArrayGep, 1) => Self::LlvmType,
            (
                Form::Binary(_)
                | Form::Compare
                | Form::Lane(_)
                | Form::Neg
                | Form::Cast
                | Form::Store,
                _,
            ) => Self::Scalar,
            _ => Self::Type,
        }
    }
}
