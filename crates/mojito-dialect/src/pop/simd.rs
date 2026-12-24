//! Upstream POP's SIMD vector ops (`POPOps.td`).
//!
//! They are `pop.simd.splat`, `pop.cast`, `pop.bitcast`,
//! `pop.simd.shuffle`, `pop.simd.select`, `pop.simd.extractelement`,
//! `pop.simd.insertelement`, `pop.simd.reduce_and`, and
//! `pop.simd.reduce_or`, spelled with `_` for an inner `.` as Pliron's op
//! names are identifiers (`pop.simd_splat`). Each takes and yields
//! `!kgen.simd` lanes, as MIR's SIMD instructions take their vectors'
//! storage. Upstream declares each `Pure`; each declares its MIR core
//! row's effects ([`MemoryEffectsInterface`]), a lane read, a lane write,
//! and a shuffle `MAY_TRAP` as MIR's rows keep a lane bound check.
//!
//! A width or dtype a template's parameter leaves open is judged by the
//! instance that closes it, unless upstream's rule compares the two slots
//! as they are spelled (a cast's widths, a shuffle's dtypes, a select's
//! mask width). The family has no gap: each MIR form is the upstream op of
//! its name, its operands upstream's types.

use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface, OneResultInterface,
};
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{op_interface_impl, pliron_op};
use pliron::input_err_noloc;
use pliron::op::Op;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::uniqued_any::Uniqued;
use pliron::value::Value;
use pliron::verify_err;

use mojito_ast::ast::Dtype;
use mojito_ir::fold as rules;
use mojito_types::ct::CtValue;
use mojito_types::mlir::storage_bits;
use mojito_types::param_expr::ParamKind;
use mojito_types::types::{ArraySize, LaneMask, SimdDtype, SimdWidth, Ty, TyKind, kgen_simd_slots};

use super::scalar::index_scalar;
use super::types::ArrayType;
use crate::effects::{MemoryEffectsInterface, side_effects};
use crate::fold::{FoldAdaptor, FoldInterface, FoldResult};
use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::new_op;
use crate::kgen::param::value::{export_value, import_value};
use crate::kgen::param::{ParamAttr, ParamPayload, PayloadNode, export_param, import_param};
use crate::kgen::types::{SimdDtypeSlot, SimdType, SimdWidthSlot};
use crate::types::{ExportContext, PayloadDtype, import_type, read};

pliron::dict_key!(
    /// The key of a `pop.simd_shuffle`'s lane mask, a `kgen.param_expr`
    /// typed `!pop.array`.
    ATTR_KEY_MASK,
    "mask"
);

/// `pop.simd.splat`: its `!kgen.scalar` operand in every lane of its
/// result. MIR's `simd.make` of one element.
#[pliron_op(
    name = "pop.simd_splat",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct SplatOp;

impl SplatOp {
    /// `scalar` in every lane of `result`.
    pub fn new(ctx: &mut Context, scalar: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![scalar], 0)
    }
}

/// `SIMDSplatOp::fold`: the vector of a constant lane, or the operand of a
/// splat into its own type.
#[op_interface_impl]
impl FoldInterface for SplatOp {
    fn fold(&self, ctx: &Context, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
        let dest = adaptor.ty(ctx, self.get_result(ctx))?;
        let scalar = adaptor.held(ctx, self.get_operand(ctx))?;
        let constant = known_slots(&dest).and_then(|slots| {
            rules::simd_make(slots, std::iter::once(Some(scalar.operand())), &dest)
        });
        match constant {
            Some(k) => Some(FoldResult::Constant(k)),
            None if dest == scalar.ty => adaptor.forward(ctx, self.get_operand(ctx)),
            None => None,
        }
    }
}

/// Upstream's verifier: the result is a `!kgen.simd` of no negative size
/// (SP1), and `SIMDSizeOneOfSameDType` between the result and the scalar
/// (SP2).
impl Verify for SplatOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let result = self.result_type(ctx);
        let simd = vector(self, ctx, result, "result")?;
        if matches!(simd.width, SimdWidthSlot::Known(width) if width < 0) {
            return verify_err!(
                self.loc(ctx),
                "`pop.simd_splat` requires a non-negative size"
            );
        }
        verify_lane(
            self,
            ctx,
            self.get_operand(ctx).get_type(ctx),
            &simd,
            "scalar",
        )
    }
}

/// `pop.cast`: its operand's lanes converted to its result's dtype, under
/// its `fastmathFlags`. MIR's `simd.cast`.
#[pliron_op(
    name = "pop.cast",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct CastOp;

impl CastOp {
    /// `input` converted to `result`.
    pub fn new(ctx: &mut Context, input: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![input], 0)
    }
}

/// `CastOp::fold`: the lane a constant host integer wraps to, or the operand
/// of a cast to its own type.
#[op_interface_impl]
impl FoldInterface for CastOp {
    fn fold(&self, ctx: &Context, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
        let dest = adaptor.ty(ctx, self.get_result(ctx))?;
        let value = adaptor.held(ctx, self.get_operand(ctx))?;
        let constant = match known_slots(&dest) {
            Some((dtype, 1)) => rules::simd_cast(&value.operand(), dtype, &dest),
            _ => None,
        };
        match constant {
            Some(k) => Some(FoldResult::Constant(k)),
            None if dest == value.ty => adaptor.forward(ctx, self.get_operand(ctx)),
            None => None,
        }
    }
}

/// Upstream's `UnboundOrBoolOrIndexOrArithmeticSIMD` on both sides (CA1),
/// and its `CastOpInterface`: the two sizes are one slot (CA2).
impl Verify for CastOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let (input, output) = (self.get_operand(ctx).get_type(ctx), self.result_type(ctx));
        let from = vector(self, ctx, input, "input")?;
        let to = vector(self, ctx, output, "result")?;
        for (simd, ty) in [(&from, input), (&to, output)] {
            if simd.dtype == SimdDtypeSlot::Address {
                return verify_err!(
                    self.loc(ctx),
                    "`pop.cast` converts bool, index, integral, or float lanes, not {}",
                    ty.disp(ctx)
                );
            }
        }
        if from.width != to.width {
            return incompatible(self, ctx, input, output);
        }
        Ok(())
    }
}

/// `pop.bitcast`: its operand's bits read as its result type. MIR's
/// `simd.bitcast`.
#[pliron_op(
    name = "pop.bitcast",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct BitcastOp;

impl BitcastOp {
    /// `input`'s bits read as `result`.
    pub fn new(ctx: &mut Context, input: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![input], 0)
    }
}

/// Upstream's `UnboundOrBoolOrArithmeticSIMD` on both sides (BC1), whose
/// `KGENDType::isArithmetic` admits `index` and `uindex` lanes too, and
/// its verifier: closed types hold as many bits (BC2).
impl Verify for BitcastOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let (input, output) = (self.get_operand(ctx).get_type(ctx), self.result_type(ctx));
        let from = vector(self, ctx, input, "input")?;
        let to = vector(self, ctx, output, "result")?;
        for (simd, ty) in [(&from, input), (&to, output)] {
            if simd.dtype == SimdDtypeSlot::Address {
                return verify_err!(
                    self.loc(ctx),
                    "`pop.bitcast` reads bool, index, integral, or float lanes, not {}",
                    ty.disp(ctx)
                );
            }
        }
        if let (Some(from), Some(to)) = (bits(&from), bits(&to))
            && from != to
        {
            return incompatible(self, ctx, input, output);
        }
        Ok(())
    }
}

/// `pop.simd.shuffle`: result lane `i` is lane `mask[i]` of its first
/// operand's lanes followed by its second's. MIR's two-operand
/// `simd.shuffle`.
#[pliron_op(
    name = "pop.simd_shuffle",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<2>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct ShuffleOp;

impl ShuffleOp {
    /// `mask`'s lanes of `lhs` followed by `rhs`, typed `result`.
    pub fn new(
        ctx: &mut Context,
        lhs: Value,
        rhs: Value,
        mask: ParamAttr,
        result: TypeHandle,
    ) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![lhs, rhs], 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MASK.clone(), mask);
        op
    }

    /// The lane mask.
    pub fn mask(&self, ctx: &Context) -> Option<ParamAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<ParamAttr>(&ATTR_KEY_MASK)
            .cloned()
    }
}

/// Upstream's `AllTypesMatch` between the operands (SH1), its
/// `AttrOfType<POP_ArrayType>` mask (SH2), and its verifier: the result's
/// dtype is the operands' (SH3), a known mask has a lane per result lane
/// (SH4), and each of its lanes is within the operands' (SH5).
impl Verify for ShuffleOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let operation = self.get_operation().deref(ctx);
        let (lhs, rhs) = (
            operation.get_operand(0).get_type(ctx),
            operation.get_operand(1).get_type(ctx),
        );
        drop(operation);
        let source = vector(self, ctx, lhs, "operand")?;
        if rhs != lhs {
            return verify_err!(
                self.loc(ctx),
                "`pop.simd_shuffle` shuffles two operands of one type, not {} and {}",
                lhs.disp(ctx),
                rhs.disp(ctx)
            );
        }
        let result = vector(self, ctx, self.result_type(ctx), "result")?;
        let Some(mask) = self.mask(ctx) else {
            return verify_err!(self.loc(ctx), "`pop.simd_shuffle` carries its `mask`");
        };
        let mask_ty = mask.payload(ctx).ty;
        if read::<ArrayType>(ctx, mask_ty).is_none() {
            return verify_err!(
                self.loc(ctx),
                "`pop.simd_shuffle`'s `mask` is a `!pop.array`, not {}",
                mask_ty.disp(ctx)
            );
        }
        if result.dtype != source.dtype {
            return verify_err!(
                self.loc(ctx),
                "`pop.simd_shuffle` expected result dtype to match operand dtypes"
            );
        }
        let Some(lanes) = known_lanes(ctx, &mask) else {
            return Ok(());
        };
        if let SimdWidthSlot::Known(width) = result.width
            && i64::try_from(lanes.len()).ok() != Some(width)
        {
            return verify_err!(
                self.loc(ctx),
                "`pop.simd_shuffle` yields {width} lanes from a mask of {}",
                lanes.len()
            );
        }
        if let SimdWidthSlot::Known(width) = source.width
            && let Some(bad) = lanes
                .iter()
                .find(|lane| !i64::try_from(**lane).is_ok_and(|lane| lane < 2 * width))
        {
            return verify_err!(
                self.loc(ctx),
                "`pop.simd_shuffle` mask element {bad} is out of bounds"
            );
        }
        Ok(())
    }
}

/// `pop.simd.select`: lane `i` of its operand 1 where lane `i` of its
/// `bool` operand 0 is set, else of its operand 2. MIR's `simd.select`.
#[pliron_op(
    name = "pop.simd_select",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<3>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct SimdSelectOp;

impl SimdSelectOp {
    /// `on_true`'s lanes where `condition`'s are set, else `on_false`'s.
    pub fn new(
        ctx: &mut Context,
        condition: Value,
        on_true: Value,
        on_false: Value,
        result: TypeHandle,
    ) -> Self {
        new_op(ctx, vec![result], vec![condition, on_true, on_false], 0)
    }
}

/// Upstream's `AllTypesMatch` between the cases and the result, a
/// `!kgen.simd` (SS1), and `TypesMatchWith` between the result and the
/// condition: `bool` lanes of the result's width (SS2).
impl Verify for SimdSelectOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let operation = self.get_operation().deref(ctx);
        let condition = operation.get_operand(0).get_type(ctx);
        let cases = [
            operation.get_operand(1).get_type(ctx),
            operation.get_operand(2).get_type(ctx),
        ];
        drop(operation);
        let result = self.result_type(ctx);
        let simd = vector(self, ctx, result, "result")?;
        if cases.iter().any(|case| *case != result) {
            return verify_err!(
                self.loc(ctx),
                "`pop.simd_select` chooses between values of its result type {}",
                result.disp(ctx)
            );
        }
        let mask = SimdType::get(
            ctx,
            simd.width,
            SimdDtypeSlot::Known(PayloadDtype(Dtype::Bool)),
        );
        if condition != mask.into() {
            return verify_err!(
                self.loc(ctx),
                "`pop.simd_select`'s condition is {}, not {}",
                mask.disp(ctx),
                condition.disp(ctx)
            );
        }
        Ok(())
    }
}

/// `pop.simd.extractelement`: lane `position` of its vector, a
/// `!kgen.scalar` of its dtype. MIR's `simd.extract`.
#[pliron_op(
    name = "pop.simd_extractelement",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<2>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct ExtractElementOp;

impl ExtractElementOp {
    /// Lane `position` of `vector`, typed `result`.
    pub fn new(ctx: &mut Context, vector: Value, position: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![vector, position], 0)
    }
}

/// `SIMDExtractElementOp::fold`: the vector itself when it is one lane, or
/// the lane a constant position picks of a constant vector.
#[op_interface_impl]
impl FoldInterface for ExtractElementOp {
    fn fold(&self, ctx: &Context, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
        let (vector, position) = {
            let operation = self.get_operation().deref(ctx);
            (operation.get_operand(0), operation.get_operand(1))
        };
        let dest = adaptor.ty(ctx, self.get_result(ctx))?;
        if adaptor.ty(ctx, vector)? == dest {
            return adaptor.forward(ctx, vector);
        }
        let (vector, position) = (adaptor.held(ctx, vector)?, adaptor.held(ctx, position)?);
        rules::simd_extract(&vector.operand(), &position.operand(), &dest).map(FoldResult::Constant)
    }
}

/// Upstream's `KGEN_SIMDType` vector (EE1), `IndexScalar` position (EE2),
/// and `SIMDSizeOneOfSameDType` between the vector and the result (EE3).
impl Verify for ExtractElementOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let operation = self.get_operation().deref(ctx);
        let (vector_ty, position) = (
            operation.get_operand(0).get_type(ctx),
            operation.get_operand(1).get_type(ctx),
        );
        drop(operation);
        let simd = vector(self, ctx, vector_ty, "vector")?;
        verify_position(self, ctx, position)?;
        verify_lane(self, ctx, self.result_type(ctx), &simd, "result")
    }
}

/// `pop.simd.insertelement`: its vector operand 0 with lane `position`
/// (operand 2) replaced by its scalar operand 1. MIR's `simd.insert`.
#[pliron_op(
    name = "pop.simd_insertelement",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<3>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct InsertElementOp;

impl InsertElementOp {
    /// `vector` with lane `position` replaced by `value`, typed `result`.
    pub fn new(
        ctx: &mut Context,
        vector: Value,
        value: Value,
        position: Value,
        result: TypeHandle,
    ) -> Self {
        new_op(ctx, vec![result], vec![vector, value, position], 0)
    }
}

/// Upstream's `AllTypesMatch` between the vector and the result, a
/// `!kgen.simd` (IE1), `SIMDSizeOneOfSameDType` between the vector and the
/// value (IE2), and its `IndexScalar` position (IE3).
impl Verify for InsertElementOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let operation = self.get_operation().deref(ctx);
        let (vector_ty, value, position) = (
            operation.get_operand(0).get_type(ctx),
            operation.get_operand(1).get_type(ctx),
            operation.get_operand(2).get_type(ctx),
        );
        drop(operation);
        let simd = vector(self, ctx, vector_ty, "vector")?;
        let result = self.result_type(ctx);
        if result != vector_ty {
            return verify_err!(
                self.loc(ctx),
                "`pop.simd_insertelement` yields its vector's type {}, not {}",
                vector_ty.disp(ctx),
                result.disp(ctx)
            );
        }
        verify_lane(self, ctx, value, &simd, "value")?;
        verify_position(self, ctx, position)
    }
}

/// The mask attribute standing for `mask`.
///
/// A known mask is upstream's constant `!pop.array<n, index>` of its
/// lanes, and a template's is its own expression. An expression that is
/// itself a constant is refused, as export would read it back as a known
/// mask.
pub fn import_mask(ctx: &Context, mask: &LaneMask) -> Result<ParamAttr> {
    match mask {
        LaneMask::Known(lanes) => {
            let element = Ty::index();
            let lanes = lanes
                .iter()
                .map(|lane| i64::try_from(*lane).map(CtValue::Index))
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(|_| pliron::input_error_noloc!("a mask lane is an `index`"))?;
            let ty = Ty::new(TyKind::PopArray {
                size: ArraySize::Known(lanes.len() as u64),
                element: element.clone(),
            });
            let value = CtValue::PopArray {
                element,
                elements: lanes,
            };
            Ok(ParamAttr(Uniqued::new(
                ctx,
                ParamPayload {
                    ty: import_type(ctx, &ty)?,
                    node: PayloadNode::Constant(import_value(ctx, &value)?),
                },
            )))
        }
        LaneMask::Attribute(expr) if matches!(expr.kind(), ParamKind::Constant(_)) => {
            input_err_noloc!("a template's lane mask `{expr}` is a constant, which is a known mask")
        }
        LaneMask::Attribute(expr) => import_param(ctx, expr),
    }
}

/// The lane mask `attr` stands for, the inverse of [`import_mask`].
pub fn export_mask(ctx: &Context, params: &ExportContext, attr: &ParamAttr) -> Result<LaneMask> {
    if let Some(lanes) = known_lanes(ctx, attr) {
        return Ok(LaneMask::Known(lanes));
    }
    export_param(ctx, params, attr).map(LaneMask::Attribute)
}

/// Declare a reduction op over a vector's lanes.
macro_rules! reduce_op {
    ($(#[$doc:meta])* $op:ident, $name:tt) => {
        $(#[$doc])*
        #[pliron_op(
            name = $name,
            format,
            interfaces = [
                NRegionsInterface<0>,
                NOpdsInterface<1>,
                OneOpdInterface,
                NResultsInterface<1>,
                OneResultInterface
            ]
        )]
        pub struct $op;

        impl $op {
            /// The reduction of `vector`'s lanes, typed `result`.
            pub fn new(ctx: &mut Context, vector: Value, result: TypeHandle) -> Self {
                new_op(ctx, vec![result], vec![vector], 0)
            }
        }

        simd_effects!($op, "simd.reduce");

        /// The reduction of one lane is that lane.
        #[op_interface_impl]
        impl FoldInterface for $op {
            fn fold(&self, ctx: &Context, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
                let vector = self.get_operand(ctx);
                let dest = adaptor.ty(ctx, self.get_result(ctx))?;
                rules::reduction_forwards(&adaptor.ty(ctx, vector)?, &dest)
                    .then(|| adaptor.forward(ctx, vector))
                    .flatten()
            }
        }

        impl Verify for $op {
            fn verify(&self, ctx: &Context) -> Result<()> {
                verify_reduce(self, ctx, self.get_operand(ctx).get_type(ctx))
            }
        }
    };
}

/// Declare `$op`'s effects, its core row `$mnemonic`'s.
macro_rules! simd_effects {
    ($op:ident, $mnemonic:literal) => {
        #[op_interface_impl]
        impl MemoryEffectsInterface for $op {
            fn core_mnemonic(&self) -> &'static str {
                $mnemonic
            }
        }

        #[op_interface_impl]
        impl SideEffects for $op {
            fn has_side_effects(&self, _ctx: &Context) -> bool {
                side_effects(self.effects())
            }
        }
    };
}

simd_effects!(SplatOp, "simd.make");
simd_effects!(CastOp, "simd.cast");
simd_effects!(BitcastOp, "simd.bitcast");
simd_effects!(ShuffleOp, "simd.shuffle");
simd_effects!(SimdSelectOp, "simd.select");
simd_effects!(ExtractElementOp, "simd.extract");
simd_effects!(InsertElementOp, "simd.insert");

reduce_op!(
    /// `pop.simd.reduce_and`: the bitwise and of a vector's lanes, every
    /// `bool` lane set. MIR's `simd.reduce and`.
    ReduceAndOp,
    "pop.simd_reduce_and"
);
reduce_op!(
    /// `pop.simd.reduce_or`: the bitwise or of a vector's lanes, some
    /// `bool` lane set. MIR's `simd.reduce or`.
    ReduceOrOp,
    "pop.simd_reduce_or"
);

/// The dtype and width of the vector type `ty`, when both are known.
fn known_slots(ty: &Ty) -> Option<(Dtype, i64)> {
    match kgen_simd_slots(ty.kind())? {
        (SimdDtype::Known(dtype), SimdWidth::Known(width)) => Some((dtype, width)),
        _ => None,
    }
}

/// The `!kgen.simd` `ty`, an op's `what`.
fn vector(op: &dyn Op, ctx: &Context, ty: TypeHandle, what: &str) -> Result<SimdType> {
    match read::<SimdType>(ctx, ty) {
        Some(simd) => Ok(simd),
        None => verify_err!(
            op.loc(ctx),
            "`{}`'s {what} is a `!kgen.simd`, not {}",
            op_name(ctx, op.get_operation()),
            ty.disp(ctx)
        ),
    }
}

/// `ty`, an op's `what`, is a lane of `simd`.
fn verify_lane(
    op: &dyn Op,
    ctx: &Context,
    ty: TypeHandle,
    simd: &SimdType,
    what: &str,
) -> Result<()> {
    if is_lane_of(ctx, ty, simd) {
        return Ok(());
    }
    verify_err!(
        op.loc(ctx),
        "`{}`'s {what} type {} is not a `!kgen.scalar` of the vector's dtype",
        op_name(ctx, op.get_operation()),
        ty.disp(ctx)
    )
}

/// The lanes of a known mask: a constant `!pop.array` of `index` lanes.
fn known_lanes(ctx: &Context, attr: &ParamAttr) -> Option<Vec<usize>> {
    let PayloadNode::Constant(value) = &attr.payload(ctx).node else {
        return None;
    };
    match export_value(ctx, &ExportContext::default(), value).ok()? {
        CtValue::PopArray { elements, .. } => elements
            .iter()
            .map(|lane| match lane {
                CtValue::Index(lane) => usize::try_from(*lane).ok(),
                _ => None,
            })
            .collect(),
        _ => None,
    }
}

/// A lane position is upstream's `IndexScalar`, `!kgen.scalar<index>`.
fn verify_position(op: &dyn Op, ctx: &Context, ty: TypeHandle) -> Result<()> {
    if ty == index_scalar(ctx)? {
        return Ok(());
    }
    verify_err!(
        op.loc(ctx),
        "`{}`'s position is a `!kgen.scalar<index>`, not {}",
        op_name(ctx, op.get_operation()),
        ty.disp(ctx)
    )
}

/// Upstream's `CastOpInterface` refusal of `input` to `output`.
fn incompatible(op: &dyn Op, ctx: &Context, input: TypeHandle, output: TypeHandle) -> Result<()> {
    verify_err!(
        op.loc(ctx),
        "`{}`'s input type {} and result type {} are cast incompatible",
        op_name(ctx, op.get_operation()),
        input.disp(ctx),
        output.disp(ctx)
    )
}

/// Whether `ty` is a lane of `simd`: a `!kgen.simd` of width one and its
/// dtype, upstream's `SIMDSizeOneOfSameDType`.
fn is_lane_of(ctx: &Context, ty: TypeHandle, simd: &SimdType) -> bool {
    ty == SimdType::get(ctx, SimdWidthSlot::Known(1), simd.dtype.clone()).into()
}

/// A reduction reads a `!kgen.simd` of `bool` or integral lanes (RD1), as
/// upstream's description requires, into a lane of its dtype
/// (`SIMDSizeOneOfSameDType`, RD2).
fn verify_reduce<T: Op + OneResultInterface>(
    op: &T,
    ctx: &Context,
    input: TypeHandle,
) -> Result<()> {
    let simd = vector(op, ctx, input, "vector")?;
    let admitted = match &simd.dtype {
        SimdDtypeSlot::Known(PayloadDtype(dtype)) => !dtype.is_float(),
        SimdDtypeSlot::Address => false,
        SimdDtypeSlot::Expr(_) => true,
    };
    if !admitted {
        return verify_err!(
            op.loc(ctx),
            "`{}` reduces bool or integral lanes, not {}",
            op_name(ctx, op.get_operation()),
            input.disp(ctx)
        );
    }
    verify_lane(op, ctx, op.result_type(ctx), &simd, "result")
}

/// The bits a closed `!kgen.simd` holds.
fn bits(simd: &SimdType) -> Option<i64> {
    match (&simd.dtype, &simd.width) {
        (SimdDtypeSlot::Known(PayloadDtype(dtype)), SimdWidthSlot::Known(width)) => {
            Some(storage_bits(*dtype, *width))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
