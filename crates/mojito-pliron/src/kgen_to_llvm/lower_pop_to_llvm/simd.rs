//! The `pop.simd` ops and `pop.bitcast` of `lower-pop-to-llvm`, and the
//! lane ops over a multi-lane `!kgen.simd`, each as `lower/simd.rs` lowers
//! the MIR form it stands for.
//!
//! The native ABI holds a multi-lane value as its storage's address and a
//! width-one value as its lane. A multi-lane operand loads as one LLVM
//! vector at its lane's alignment, `bool` lanes as the `<N x i1>` they
//! compute as, and a multi-lane result stores so into fresh storage of its
//! layout, as `simd_load_vector` and `simd_store_vector` move them:
//!
//! - `pop.simd_splat` is its lane, or the lane in every lane of a vector;
//! - `pop.bitcast` is one LLVM `bitcast` between the two sides' compute
//!   types;
//! - `pop.simd_shuffle` is one `shufflevector` of its two operands, each
//!   width-one operand lifted to a one-lane vector, or the one lane a
//!   one-lane mask names;
//! - `pop.simd_select` selects lanes by its `<N x i1>` mask, or by the
//!   `i1` of a width-one one;
//! - `pop.simd_extractelement` and `pop.simd_insertelement` trap on a
//!   position past the vector's lanes, as a lane read traps on the VM,
//!   then read or write that lane;
//! - `pop.simd_reduce_and` and `_or` are `llvm.vector.reduce.and` and
//!   `.or` over the lanes, a width-one vector its lane;
//! - a lane op, `pop.cmp`, `pop.neg`, `mojito.not`, or `pop.cast` computes
//!   vectors of its result's width ([`Site::lanes`]) by the scalar
//!   lowering of [`super::arith`];
//! - `pop.call_llvm_intrinsic` calls its intrinsic over each operand's
//!   vector or lane, its name mangled by the overloaded operands' and
//!   result's types, as `lower_llvm_intrinsic` calls it: a flag operand is
//!   the `immarg` `false`, `llvm.donothing`, `llvm.trap`, and
//!   `llvm.assume` return nothing, and a result LLVM translation sees as a
//!   literal struct (a `_RegisterPackType`'s) stores each element's vector
//!   at its offset in fresh storage.

use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::Context;
use pliron::irbuild::inserter::{Inserter, OpInsertionPoint};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron_llvm::attributes::{FCmpPredicateAttr, FastmathFlagsAttr, ICmpPredicateAttr};
use pliron_llvm::op_interfaces::{AlignableOpInterface, CastOpInterface, FastMathFlags};
use pliron_llvm::ops::{
    BitcastOp, CallIntrinsicOp, ExtractElementOp, ExtractValueOp, FCmpOp, FPToSIOp,
    InsertElementOp, LoadOp, PoisonOp, SelectOp, ShuffleVectorOp, StoreOp,
};
use pliron_llvm::types::{
    FuncType, StructLayout, StructType as LlvmStructType, VectorType, VectorTypeKind, VoidType,
};

use mojito_ast::ast::{Dtype, InfixOp};
use mojito_dialect::hlcf::ops::IfOp;
use mojito_dialect::kgen::constant::export_constant;
use mojito_dialect::kgen::types::SimdWidthSlot;
use mojito_dialect::pop::call::CallLlvmIntrinsicOp;
use mojito_dialect::pop::scalar::{Lanes, simd_lanes};
use mojito_dialect::pop::simd::{ShuffleOp, export_mask};
use mojito_mir::mir::Const;
use mojito_native::native::layout::Layout;
use mojito_types::llvm_intrinsic::{LlvmIntrinsic, OverloadSlot};
use mojito_types::types::{LaneMask, Ty, TyKind, canonical_simd_ty};
use pliron::builtin::attributes::StringAttr;

use super::super::constants::scalar_constant;
use super::super::llvm_lowering_utils::{
    byte_offset, cast, entry_storage, insert, integer, pointer, yielding_block,
};
use super::{Form, Site, i1};
use crate::TrapCategory;
use crate::lower::{LowerTy, ScalarTy, lane_suffix, simd_dims, simd_mangle};

impl Site<'_, '_> {
    /// The value a `pop.simd` op or `pop.bitcast` computes.
    pub(super) fn lower_vector(&mut self, ctx: &mut Context, form: Form) -> Result<Value> {
        let operands: Vec<Value> = self.op.deref(ctx).operands().collect();
        match (form, operands.as_slice()) {
            (Form::Splat, [lane]) => self.splat(ctx, *lane),
            (Form::Bitcast, [value]) => self.bitcast(ctx, *value),
            (Form::Shuffle, [lhs, rhs]) => self.shuffle(ctx, *lhs, *rhs),
            (Form::SimdSelect, [condition, yes, no]) => {
                self.simd_select(ctx, *condition, *yes, *no)
            }
            (Form::Extract, [vector, position]) => self.extract(ctx, *vector, *position),
            (Form::Insert, [vector, value, position]) => {
                self.insert_lane(ctx, *vector, *value, *position)
            }
            (Form::Reduce(operator), [vector]) => self.reduce(ctx, operator, *vector),
            _ => Err(self.refuse(ctx, "whose operands its form does not take")),
        }
    }

    /// `pop.call_llvm_intrinsic` over `args`: the intrinsic's call, its
    /// result stored as the op's result holds it, `None` for an intrinsic
    /// that returns nothing.
    pub(super) fn lower_llvm_intrinsic(
        &mut self,
        ctx: &mut Context,
        args: &[Value],
    ) -> Result<Option<Value>> {
        let intrinsic = Operation::get_op::<CallLlvmIntrinsicOp>(self.op, ctx)
            .and_then(|call| call.intrinsic(ctx))
            .map(|name| export_constant(ctx, self.converter.params(), &name))
            .transpose()?;
        let Some(intrinsic) = intrinsic.as_ref().and_then(Const::llvm_intrinsic) else {
            return Err(self.refuse(
                ctx,
                &format!("of the LLVM intrinsic `{intrinsic:?}` outside the subset"),
            ));
        };
        let yields = self.op.deref(ctx).get_num_results() == 1;
        match (intrinsic, args) {
            (LlvmIntrinsic::Donothing | LlvmIntrinsic::Trap, []) if !yields => {
                self.call_void(ctx, intrinsic.name(), Vec::new());
                return Ok(None);
            }
            (LlvmIntrinsic::Assume, [condition]) if !yields => {
                let condition = self.scalar(ctx, *condition, ScalarTy::of_dtype(Dtype::Bool));
                self.call_void(ctx, intrinsic.name(), vec![condition]);
                return Ok(None);
            }
            _ if !yields => {
                return Err(self.refuse(ctx, &format!("of `{}` with no result", intrinsic.name())));
            }
            _ => {}
        }
        let result = self.op.deref(ctx).get_result(0).get_type(ctx);
        let result_ty = self.converter.ty(ctx, result)?;
        let elements = match self
            .converter
            .declarations()
            .translated_intrinsic_type(&result_ty)
            .kind()
        {
            TyKind::Tuple(elements) => Some(elements.clone()),
            _ => None,
        };
        let shape = match &elements {
            Some(elements) => elements.first().and_then(intrinsic_shape),
            None => intrinsic_shape(&result_ty),
        };
        let Some(shape) = shape else {
            return Err(self.refuse(ctx, "over values no `!kgen.simd` types"));
        };
        let mut shapes = Vec::with_capacity(args.len());
        let mut values = Vec::with_capacity(args.len());
        for (position, arg) in args.iter().enumerate() {
            if intrinsic.is_flag(position) {
                values.push(integer(ctx, self.rewriter, &self.loc, 1, 0));
                shapes.push(None);
                continue;
            }
            let ty = self.converter.ty(ctx, arg.get_type(ctx))?;
            let Some((dtype, width)) = intrinsic_shape(&ty) else {
                return Err(self.refuse(ctx, "over values no `!kgen.simd` types"));
            };
            values.push(self.vector_or_lane(ctx, *arg, dtype, width)?);
            shapes.push(Some((dtype, width)));
        }
        let lane_ty = shape_ty(ctx, shape);
        let return_ty = match &elements {
            Some(elements) => LlvmStructType::get_unnamed(
                ctx,
                (vec![lane_ty; elements.len()], StructLayout::Unpacked),
            )
            .into(),
            None => lane_ty,
        };
        let mut name = intrinsic.name().to_string();
        for slot in intrinsic.overloads() {
            let overloaded = match slot {
                OverloadSlot::Result => Some(shape),
                OverloadSlot::Operand(position) => shapes.get(*position).copied().flatten(),
            };
            let Some((dtype, width)) = overloaded else {
                return Err(self.refuse(
                    ctx,
                    &format!("of `{}` overloaded on a flag operand", intrinsic.name()),
                ));
            };
            name.push('.');
            name.push_str(&if width > 1 {
                simd_mangle(dtype, width as usize)
            } else {
                lane_suffix(dtype)
            });
        }
        let value = self.call(ctx, &name, return_ty, values);
        if let Some(elements) = elements {
            return self.store_elements(ctx, &elements, value).map(Some);
        }
        if shape.1 == 1 {
            return Ok(Some(value));
        }
        let LowerTy::Aggregate { layout, .. } = self.converter.lower(ctx, self.function, result)?
        else {
            return Err(self.refuse(ctx, "whose multi-lane result no storage holds"));
        };
        let entry = self.entry(ctx)?;
        let storage = entry_storage(ctx, self.rewriter, entry, layout);
        let align = self.lane_align(ctx, shape.0)?;
        self.store_at(ctx, value, storage, align);
        Ok(Some(storage))
    }

    /// A lane op over multi-lane lanes: its lanes computed as vectors of
    /// its result's width, stored into fresh storage, as
    /// `lower_simd_binop` and `lower_pop` compute them.
    pub(super) fn lower_lanes(&mut self, ctx: &mut Context, form: Form) -> Result<Value> {
        let operands: Vec<Value> = self.op.deref(ctx).operands().collect();
        let result = self.op.deref(ctx).get_result(0).get_type(ctx);
        let (_, width) = self.vector_shape(ctx, result)?;
        self.lanes = Some(width);
        let value = self.compute(ctx, form, &operands)?;
        self.lanes = None;
        self.store_result(ctx, value)
    }

    /// `value` as an op over `scalar` lanes reads it: an LLVM vector of
    /// [`Self::lanes`] loaded from its storage, or the scalar itself.
    pub(super) fn lanes_of(
        &mut self,
        ctx: &mut Context,
        value: Value,
        scalar: ScalarTy,
    ) -> Result<Value> {
        if self.lanes.is_none() {
            return Ok(self.scalar(ctx, value, scalar));
        }
        let (dtype, width) = self.vector_shape(ctx, value.get_type(ctx))?;
        self.load_vector(ctx, value, dtype, width)
    }

    /// The dtype and width of the `!kgen.simd` `ty`, both known and the
    /// width positive, as a concrete program's are.
    pub(super) fn vector_shape(&self, ctx: &Context, ty: TypeHandle) -> Result<(Dtype, u32)> {
        match simd_lanes(ctx, ty) {
            Some((SimdWidthSlot::Known(width), Lanes::Known(dtype))) => u32::try_from(width)
                .ok()
                .filter(|width| *width > 0)
                .map(|width| (dtype, width))
                .ok_or_else(|| self.refuse(ctx, "over a `!kgen.simd` of no lanes")),
            Some(_) => Err(self.refuse(
                ctx,
                "over a `!kgen.simd` whose width or dtype is open, or of address lanes",
            )),
            None => Err(self.refuse(ctx, "over a value no `!kgen.simd` types")),
        }
    }

    /// `lane` in every lane of a vector of [`Self::lanes`], or `lane`
    /// itself while the op computes scalars.
    pub(super) fn splat_lanes(&mut self, ctx: &mut Context, lane: Value) -> Value {
        match self.lanes {
            Some(width) => self.splat_value(ctx, lane, width),
            None => lane,
        }
    }

    /// Whether any lane of the `<N x i1>` `mask` is set:
    /// `llvm.vector.reduce.or`, as `simd_mask_any` reads it.
    pub(super) fn any_lane(&mut self, ctx: &mut Context, mask: Value) -> Result<Value> {
        let ty = mask.get_type(ctx);
        let width = ty
            .deref(ctx)
            .downcast_ref::<VectorType>()
            .map(VectorType::num_elements);
        let Some(width) = width else {
            return Err(self.refuse(ctx, "whose condition is neither an `i1` nor a vector"));
        };
        let name = format!("llvm.vector.reduce.or.v{width}i1");
        Ok(self.call(ctx, &name, i1(ctx), vec![mask]))
    }

    /// A float to an integer cast of [`Self::lanes`] lanes, as
    /// `simd_cast_float_to_int_vector` computes it: when every lane's
    /// magnitude is below `2^(k-1)`, one `fptosi` at `k` bits (32 for a
    /// target of up to 32, else 64) resized to `bits`; otherwise each
    /// lane through `llvm.fptosi.sat.i128.f64`, as a scalar cast converts
    /// it. An `hlcf.if` on the guard stores either into fresh storage,
    /// which `lower-control-flow` turns into the MIR lowering's blocks.
    pub(super) fn float_to_int_lanes(
        &mut self,
        ctx: &mut Context,
        source: ScalarTy,
        value: Value,
        bits: u32,
    ) -> Result<Value> {
        let Some(width) = self.lanes else {
            return Err(self.refuse(ctx, "of a vector of no known width"));
        };
        let (value, dtype) = match source {
            ScalarTy::Float64 => (value, Dtype::Float64),
            ScalarTy::Sized(Dtype::Float32) => (value, Dtype::Float32),
            ScalarTy::Sized(Dtype::Float16) => (self.widen(ctx, value), Dtype::Float64),
            other => return Err(self.refuse(ctx, &format!("from a `{}` lane", other.name()))),
        };
        let (exact, threshold, threshold_f32) = if bits <= 32 {
            (32, 2_147_483_648.0_f64, 2_147_483_648.0_f32)
        } else {
            (
                64,
                9_223_372_036_854_775_808.0_f64,
                9_223_372_036_854_775_808.0_f32,
            )
        };
        let float_ty = value.get_type(ctx);
        let fabs = format!("llvm.fabs.{}", self.mangle(dtype));
        let magnitude = self.intrinsic(
            ctx,
            &fabs,
            float_ty,
            vec![value],
            FastmathFlagsAttr::default(),
        );
        let limit = match dtype {
            Dtype::Float32 => scalar_constant(
                ctx,
                self.rewriter,
                &self.loc,
                ScalarTy::Sized(Dtype::Float32),
                &threshold_f32.to_le_bytes(),
            ),
            _ => scalar_constant(
                ctx,
                self.rewriter,
                &self.loc,
                ScalarTy::Float64,
                &threshold.to_le_bytes(),
            ),
        }
        .map_err(|what| self.refuse(ctx, &what))?;
        let limit = self.splat_lanes(ctx, limit);
        let outside = FCmpOp::new(ctx, FCmpPredicateAttr::UGE, magnitude, limit);
        outside.set_fast_math_flags(ctx, FastmathFlagsAttr::default());
        let outside = self.push(ctx, outside.get_operation());
        let any_outside = self.any_lane(ctx, outside)?;

        let lane_ty: TypeHandle = IntegerType::get(ctx, bits, Signedness::Signless).into();
        let target = self.shaped(ctx, lane_ty);
        let align = u64::from(bits / 8);
        let entry = self.entry(ctx)?;
        let storage = entry_storage(
            ctx,
            self.rewriter,
            entry,
            Layout::new(u64::from(width) * align, align),
        );
        let branch = IfOp::new(ctx, any_outside, Vec::new(), 0).get_operation();
        let slow = yielding_block(ctx, branch, 0, &self.loc);
        let fast = yielding_block(ctx, branch, 1, &self.loc);
        insert(ctx, self.rewriter, branch, &self.loc);

        self.rewriter
            .set_insertion_point(OpInsertionPoint::BeforeOperation(slow));
        let wide = match dtype {
            Dtype::Float32 => self.widen(ctx, value),
            _ => value,
        };
        let lanes = self.lanes.take();
        let mut out = {
            let op = PoisonOp::new(ctx, target).get_operation();
            self.push(ctx, op)
        };
        for lane in 0..width {
            let position = integer(ctx, self.rewriter, &self.loc, 64, u64::from(lane));
            let lane_value = {
                let op = ExtractElementOp::new(ctx, wide, position).get_operation();
                self.push(ctx, op)
            };
            let saturated = self.saturated_i128(ctx, lane_value);
            let narrowed = self.resize(ctx, saturated, (128, true), bits);
            let op = InsertElementOp::new(ctx, out, narrowed, position).get_operation();
            out = self.push(ctx, op);
        }
        self.lanes = lanes;
        self.store_at(ctx, out, storage, align);

        self.rewriter
            .set_insertion_point(OpInsertionPoint::BeforeOperation(fast));
        let exact_ty = self.shaped(
            ctx,
            IntegerType::get(ctx, exact, Signedness::Signless).into(),
        );
        let converted = {
            let op = FPToSIOp::new(ctx, value, exact_ty).get_operation();
            self.push(ctx, op)
        };
        let converted = self.resize(ctx, converted, (exact, true), bits);
        self.store_at(ctx, converted, storage, align);

        self.rewriter
            .set_insertion_point(OpInsertionPoint::BeforeOperation(self.op));
        Ok(self.load_at(ctx, storage, target, align))
    }

    /// The multi-lane result's `vector` stored into fresh storage of its
    /// layout, whose address the result is.
    fn store_result(&mut self, ctx: &mut Context, vector: Value) -> Result<Value> {
        let result = self.op.deref(ctx).get_result(0).get_type(ctx);
        let (dtype, _) = self.vector_shape(ctx, result)?;
        let LowerTy::Aggregate { layout, .. } = self.converter.lower(ctx, self.function, result)?
        else {
            return Err(self.refuse(ctx, "whose multi-lane result no storage holds"));
        };
        let entry = self.entry(ctx)?;
        let storage = entry_storage(ctx, self.rewriter, entry, layout);
        let align = self.lane_align(ctx, dtype)?;
        self.store_at(ctx, vector, storage, align);
        Ok(storage)
    }

    /// The vector of `width` `dtype` lanes the multi-lane `value`'s
    /// storage holds.
    fn load_vector(
        &mut self,
        ctx: &mut Context,
        value: Value,
        dtype: Dtype,
        width: u32,
    ) -> Result<Value> {
        let address = cast(ctx, self.rewriter, &self.loc, value, pointer(ctx));
        let ty = vector_ty(ctx, dtype, width);
        let align = self.lane_align(ctx, dtype)?;
        Ok(self.load_at(ctx, address, ty, align))
    }

    /// `lane` in every one of `width` lanes: an insert into lane 0 of a
    /// poison vector and a zero-mask shuffle, as `simd_splat_value`
    /// builds it.
    fn splat_value(&mut self, ctx: &mut Context, lane: Value, width: u32) -> Value {
        let lane_ty = lane.get_type(ctx);
        let vector_ty = VectorType::get(ctx, lane_ty, width, VectorTypeKind::Fixed).into();
        let poison = {
            let op = PoisonOp::new(ctx, vector_ty).get_operation();
            self.push(ctx, op)
        };
        let zero = integer(ctx, self.rewriter, &self.loc, 64, 0);
        let seeded = {
            let op = InsertElementOp::new(ctx, poison, lane, zero).get_operation();
            self.push(ctx, op)
        };
        let op = ShuffleVectorOp::new(ctx, seeded, seeded, vec![0; width as usize]).get_operation();
        self.push(ctx, op)
    }

    /// `value`'s lanes: a vector loaded from the storage of a multi-lane
    /// value, or the lane of a width-one one.
    fn vector_or_lane(
        &mut self,
        ctx: &mut Context,
        value: Value,
        dtype: Dtype,
        width: u32,
    ) -> Result<Value> {
        if width > 1 {
            return self.load_vector(ctx, value, dtype, width);
        }
        Ok(self.scalar(ctx, value, ScalarTy::of_dtype(dtype)))
    }

    /// The alignment of one `dtype` lane, which every vector load and
    /// store declares, as the MIR lowering's `simd_lane_layout` gives it.
    fn lane_align(&self, ctx: &Context, dtype: Dtype) -> Result<u64> {
        self.converter
            .layout()
            .layout_of(&canonical_simd_ty(dtype, 1))
            .map(|layout| layout.align)
            .map_err(|error| self.refuse(ctx, &format!("over a lane of no layout ({error})")))
    }

    /// Store `value` at `address`, aligned to `align`.
    fn store_at(&mut self, ctx: &mut Context, value: Value, address: Value, align: u64) {
        let store = StoreOp::new(ctx, value, address);
        store.set_alignment(ctx, align_u32(align));
        insert(ctx, self.rewriter, store.get_operation(), &self.loc);
    }

    /// The `ty` at `address`, aligned to `align`.
    fn load_at(&mut self, ctx: &mut Context, address: Value, ty: TypeHandle, align: u64) -> Value {
        let load = LoadOp::new(ctx, address, ty);
        load.set_alignment(ctx, align_u32(align));
        self.push(ctx, load.get_operation())
    }

    /// The `i64` position `position`, after a trap unless it is below
    /// `width`, as the MIR lowering's `emit_index_guard` checks a lane
    /// index.
    fn lane_guard(&mut self, ctx: &mut Context, position: Value, width: u32) -> Result<Value> {
        let position = self.scalar(ctx, position, ScalarTy::Int);
        let limit = integer(ctx, self.rewriter, &self.loc, 64, u64::from(width));
        let invalid = self.icmp(ctx, ICmpPredicateAttr::UGE, position, limit);
        self.trap_if(ctx, invalid, TrapCategory::UnhandledError)?;
        Ok(position)
    }

    /// The call of the LLVM intrinsic `name` over `operands`, returning
    /// `result`.
    fn call(
        &mut self,
        ctx: &mut Context,
        name: &str,
        result: TypeHandle,
        operands: Vec<Value>,
    ) -> Value {
        let params = operands.iter().map(|value| value.get_type(ctx)).collect();
        let fn_ty = FuncType::get(ctx, result, params, false);
        let op = CallIntrinsicOp::new(ctx, StringAttr::new(name.to_string()), fn_ty, operands)
            .get_operation();
        self.push(ctx, op)
    }

    /// The call of the LLVM intrinsic `name` over `operands`, returning
    /// nothing.
    fn call_void(&mut self, ctx: &mut Context, name: &str, operands: Vec<Value>) {
        let params = operands.iter().map(|value| value.get_type(ctx)).collect();
        let void = VoidType::get(ctx).to_handle();
        let fn_ty = FuncType::get(ctx, void, params, false);
        let op = CallIntrinsicOp::new(ctx, StringAttr::new(name.to_string()), fn_ty, operands)
            .get_operation();
        insert(ctx, self.rewriter, op, &self.loc);
    }

    /// Each vector of an intrinsic's literal-struct result `value` stored
    /// at its offset in fresh storage laid out as `elements`, as
    /// `store_struct_result` stores them.
    fn store_elements(
        &mut self,
        ctx: &mut Context,
        elements: &[Ty],
        value: Value,
    ) -> Result<Value> {
        let composed = self
            .converter
            .layout()
            .struct_layout(elements)
            .map_err(|error| self.refuse(ctx, &format!("of no layout ({error})")))?;
        let entry = self.entry(ctx)?;
        let storage = entry_storage(ctx, self.rewriter, entry, composed.layout);
        for (index, (element, offset)) in elements.iter().zip(&composed.offsets).enumerate() {
            let Some((dtype, _)) = intrinsic_shape(element) else {
                return Err(self.refuse(
                    ctx,
                    &format!("of a struct result element of type `{element}`"),
                ));
            };
            let position = u32::try_from(index).unwrap_or(u32::MAX);
            let extract = ExtractValueOp::new(ctx, value, vec![position])
                .map_err(|error| self.refuse(ctx, &format!("of a struct result ({error})")))?;
            let lanes = self.push(ctx, extract.get_operation());
            let address = byte_offset(ctx, self.rewriter, &self.loc, storage, *offset);
            let align = self.lane_align(ctx, dtype)?;
            self.store_at(ctx, lanes, address, align);
        }
        Ok(storage)
    }

    /// `value`'s lanes as a vector, a width-one value's lane lifted to a
    /// one-lane one, as `simd_operand_vector` reads a shuffle's operand.
    fn vector_operand(
        &mut self,
        ctx: &mut Context,
        value: Value,
        dtype: Dtype,
        width: u32,
    ) -> Result<Value> {
        let lanes = self.vector_or_lane(ctx, value, dtype, width)?;
        if width > 1 {
            return Ok(lanes);
        }
        Ok(self.splat_value(ctx, lanes, 1))
    }

    /// `pop.simd_splat`: the lane, or a vector of it in every lane.
    fn splat(&mut self, ctx: &mut Context, lane: Value) -> Result<Value> {
        let result = self.op.deref(ctx).get_result(0).get_type(ctx);
        let (dtype, width) = self.vector_shape(ctx, result)?;
        let lane = self.scalar(ctx, lane, ScalarTy::of_dtype(dtype));
        if width == 1 {
            return Ok(lane);
        }
        let vector = self.splat_value(ctx, lane, width);
        self.store_result(ctx, vector)
    }

    /// `pop.bitcast`: one `bitcast` between the operand's and the
    /// result's compute types, as `lower_simd_bitcast` does.
    fn bitcast(&mut self, ctx: &mut Context, value: Value) -> Result<Value> {
        let (source_dtype, source_width) = self.vector_shape(ctx, value.get_type(ctx))?;
        let result = self.op.deref(ctx).get_result(0).get_type(ctx);
        let (dtype, width) = self.vector_shape(ctx, result)?;
        let source = self.vector_or_lane(ctx, value, source_dtype, source_width)?;
        let target = if width > 1 {
            vector_ty(ctx, dtype, width)
        } else {
            ScalarTy::of_dtype(dtype).handle(ctx)
        };
        let bits = {
            let op = BitcastOp::new(ctx, source, target).get_operation();
            self.push(ctx, op)
        };
        if width > 1 {
            return self.store_result(ctx, bits);
        }
        Ok(bits)
    }

    /// `pop.simd_shuffle`: lane `mask[i]` of the operands' lanes, one
    /// after the other, as `lower_simd_shuffle` gathers them.
    fn shuffle(&mut self, ctx: &mut Context, lhs: Value, rhs: Value) -> Result<Value> {
        let mask = Operation::get_op::<ShuffleOp>(self.op, ctx).and_then(|op| op.mask(ctx));
        let Some(mask) = mask else {
            return Err(self.refuse(ctx, "which carries no `mask`"));
        };
        let LaneMask::Known(mask) = export_mask(ctx, self.converter.params(), &mask)? else {
            return Err(self.refuse(ctx, "whose mask is a template's"));
        };
        let (dtype, width) = self.vector_shape(ctx, lhs.get_type(ctx))?;
        let lanes = width as usize;
        if mask.iter().any(|index| *index >= 2 * lanes) {
            return Err(self.refuse(ctx, "whose mask names a lane past its operands'"));
        }
        let first = self.vector_operand(ctx, lhs, dtype, width)?;
        let second = self.vector_operand(ctx, rhs, dtype, width)?;
        if let [index] = mask.as_slice() {
            let (operand, lane) = match index.checked_sub(lanes) {
                Some(lane) => (second, lane),
                None => (first, *index),
            };
            let position = integer(ctx, self.rewriter, &self.loc, 64, lane as u64);
            let op = ExtractElementOp::new(ctx, operand, position).get_operation();
            return Ok(self.push(ctx, op));
        }
        let mask = mask
            .iter()
            .map(|index| i32::try_from(*index))
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| self.refuse(ctx, "whose mask names a lane past `i32`"))?;
        let shuffle = {
            let op = ShuffleVectorOp::new(ctx, first, second, mask).get_operation();
            self.push(ctx, op)
        };
        self.store_result(ctx, shuffle)
    }

    /// `pop.simd_select`: each lane of `yes` whose lane of `condition` is
    /// set, else of `no`, as `lower_simd_select` selects them.
    fn simd_select(
        &mut self,
        ctx: &mut Context,
        condition: Value,
        yes: Value,
        no: Value,
    ) -> Result<Value> {
        let result = self.op.deref(ctx).get_result(0).get_type(ctx);
        let (dtype, width) = self.vector_shape(ctx, result)?;
        let condition = self.vector_or_lane(ctx, condition, Dtype::Bool, width)?;
        let yes = self.vector_or_lane(ctx, yes, dtype, width)?;
        let no = self.vector_or_lane(ctx, no, dtype, width)?;
        let selected = {
            let op = SelectOp::new(ctx, condition, yes, no).get_operation();
            self.push(ctx, op)
        };
        if width > 1 {
            return self.store_result(ctx, selected);
        }
        Ok(selected)
    }

    /// `pop.simd_extractelement`: lane `position` of `vector`, which
    /// traps past its lanes, as `lower_simd_extract` reads it.
    fn extract(&mut self, ctx: &mut Context, vector: Value, position: Value) -> Result<Value> {
        let (dtype, width) = self.vector_shape(ctx, vector.get_type(ctx))?;
        let position = self.lane_guard(ctx, position, width)?;
        if width == 1 {
            return Ok(self.scalar(ctx, vector, ScalarTy::of_dtype(dtype)));
        }
        let vector = self.load_vector(ctx, vector, dtype, width)?;
        let op = ExtractElementOp::new(ctx, vector, position).get_operation();
        Ok(self.push(ctx, op))
    }

    /// `pop.simd_insertelement`: `vector` with lane `position` replaced by
    /// `value`, which traps past its lanes, as `lower_simd_insert` writes
    /// it.
    fn insert_lane(
        &mut self,
        ctx: &mut Context,
        vector: Value,
        value: Value,
        position: Value,
    ) -> Result<Value> {
        let (dtype, width) = self.vector_shape(ctx, vector.get_type(ctx))?;
        let position = self.lane_guard(ctx, position, width)?;
        let lane = self.scalar(ctx, value, ScalarTy::of_dtype(dtype));
        if width == 1 {
            return Ok(lane);
        }
        let vector = self.load_vector(ctx, vector, dtype, width)?;
        let inserted = {
            let op = InsertElementOp::new(ctx, vector, lane, position).get_operation();
            self.push(ctx, op)
        };
        self.store_result(ctx, inserted)
    }

    /// `pop.simd_reduce_and` or `_or`: `llvm.vector.reduce.and` or `.or`
    /// over the lanes, as `lower_simd_reduce` reduces them; a width-one
    /// vector's lane.
    fn reduce(&mut self, ctx: &mut Context, operator: InfixOp, vector: Value) -> Result<Value> {
        let (dtype, width) = self.vector_shape(ctx, vector.get_type(ctx))?;
        let lane = ScalarTy::of_dtype(dtype);
        if width == 1 {
            return Ok(self.scalar(ctx, vector, lane));
        }
        let vector = self.load_vector(ctx, vector, dtype, width)?;
        let reduction = match operator {
            InfixOp::BitAnd => "and",
            _ => "or",
        };
        let name = format!(
            "llvm.vector.reduce.{reduction}.v{width}{}",
            lane_suffix(dtype)
        );
        let lane_ty = lane.handle(ctx);
        Ok(self.call(ctx, &name, lane_ty, vec![vector]))
    }
}

/// The lane a vector of `dtype` lanes computes over: an `Int` or `UInt`
/// lane is a 64-bit sized lane, as `lower_simd_binop` computes it, so `//`
/// by a zero lane is zero rather than a trap.
pub(super) const fn vector_lane(dtype: Dtype) -> ScalarTy {
    match ScalarTy::of_dtype(dtype) {
        ScalarTy::Int => ScalarTy::Sized(Dtype::Int64),
        ScalarTy::UInt => ScalarTy::Sized(Dtype::UInt64),
        lane => lane,
    }
}

/// The [`vector_lane`] of `ty`, if it is a `!kgen.simd` of other than one
/// lane, of a known dtype.
pub(super) fn multi_lane(ctx: &Context, ty: TypeHandle) -> Option<ScalarTy> {
    match simd_lanes(ctx, ty)? {
        (width, Lanes::Known(dtype)) if width != SimdWidthSlot::Known(1) => {
            Some(vector_lane(dtype))
        }
        _ => None,
    }
}

/// Whether `ty` is a `!kgen.simd` of other than one lane, which the
/// native ABI holds as its storage's address.
pub(super) fn is_multi_lane(ctx: &Context, ty: TypeHandle) -> bool {
    simd_lanes(ctx, ty).is_some_and(|(width, _)| width != SimdWidthSlot::Known(1))
}

/// The dtype and width of an intrinsic's operand or result of type `ty`,
/// as `lower_llvm_intrinsic` reads a register's: a `!kgen.simd`, or a
/// `Bool`, `llvm.expect`'s, as one `bool` lane.
fn intrinsic_shape(ty: &Ty) -> Option<(Dtype, u32)> {
    simd_dims(ty)
        .and_then(|(dtype, width)| Some((dtype, u32::try_from(width).ok()?)))
        .or_else(|| ty.is_bool().then_some((Dtype::Bool, 1)))
}

/// The LLVM type of an intrinsic's operand or result of `shape`: a vector
/// of its lanes, or the lane.
fn shape_ty(ctx: &Context, (dtype, width): (Dtype, u32)) -> TypeHandle {
    if width > 1 {
        vector_ty(ctx, dtype, width)
    } else {
        ScalarTy::of_dtype(dtype).handle(ctx)
    }
}

/// `<width x lane>` of `dtype`'s compute lane.
fn vector_ty(ctx: &Context, dtype: Dtype, width: u32) -> TypeHandle {
    let lane = ScalarTy::of_dtype(dtype).handle(ctx);
    VectorType::get(ctx, lane, width, VectorTypeKind::Fixed).into()
}

/// An alignment as `llvm.load` and `llvm.store` declare it.
fn align_u32(align: u64) -> u32 {
    u32::try_from(align).unwrap_or(u32::MAX)
}
