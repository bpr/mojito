//! Gaps of the scalar ops.
//!
//! - `mojito.not` ([`NotOp`]) negates a condition, MIR's `unary not`.
//!   Upstream's `not x` calls `x.__bool__().__invert__()`, whose builtin
//!   body is `pop.simd.xor` of the condition and `#kgen.simd<true>`.
//! - `mojito.operator_call` ([`OperatorCallOp`]) applies an operator
//!   through the method the checker resolved it to, a `binary` carrying
//!   `resolved`. Every one the corpus spells resolves to a
//!   `__trait_dispatch` symbol, where upstream calls the bound's witness
//!   through `kgen.call_param`.
//! - `mojito_fastmath_form` is a `fastmathFlags` constant's MIR form, where
//!   its value alone reads as another
//!   ([`crate::mojito::constant::ConstFormAttr`]).

use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface, OneResultInterface,
    SameOperandsAndResultType, SameOperandsType, SameResultsType,
};
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, op_interface_impl, pliron_attr,
    pliron_op,
};
use pliron::op::Op;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_mir::mir::core::Effects;

use super::call::OptionalBound;
use crate::fold::{FoldAdaptor, FoldInterface, FoldResult};
use crate::hlcf::ops::{is_condition, new_op};
use crate::pop::scalar::{ScalarEffects, operator_folds};

pliron::dict_key!(
    /// The key of a `fastmathFlags` constant's form
    /// ([`crate::mojito::constant::ConstFormAttr`]).
    ATTR_KEY_MOJITO_FASTMATH_FORM,
    "mojito_fastmath_form"
);
pliron::dict_key!(
    /// The key of a `mojito.operator_call`'s [`OperatorCallAttr`].
    ATTR_KEY_MOJITO_OPERATOR_CALL,
    "mojito_operator_call"
);

/// `mojito.operator_call<operator, resolved, refined_bound>`, the gap of a
/// resolved operator.
///
/// It holds the binary operator a `mojito.operator_call` applies (its
/// source spelling, `InfixOp::symbol`), the method the checker resolved it
/// to, and the bound that method was selected through.
#[pliron_attr(
    name = "mojito.operator_call",
    format = "`<` $operator `, ` $resolved `, ` $refined_bound `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct OperatorCallAttr {
    pub operator: String,
    pub resolved: String,
    pub refined_bound: OptionalBound,
}

/// `mojito.not`: the condition its operand holds, negated.
#[pliron_op(
    name = "mojito.not",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface,
        SameOperandsType,
        SameResultsType,
        SameOperandsAndResultType
    ]
)]
pub struct NotOp;

impl NotOp {
    /// The negation of `condition`, typed `result`.
    pub fn new(ctx: &mut Context, condition: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![condition], 0)
    }
}

operator_folds!(NotOp);

#[op_interface_impl]
impl ScalarEffects for NotOp {
    fn effects(&self) -> Effects {
        Effects::PURE
    }
}

#[op_interface_impl]
impl SideEffects for NotOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        false
    }
}

/// The operand is a condition (NT1): upstream's `!kgen.scalar<bool>`, or,
/// as R3079's gap, a `Bool` or an `i1`.
impl Verify for NotOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let ty = self.get_operand(ctx).get_type(ctx);
        if !is_condition(ctx, ty) {
            return verify_err!(
                self.loc(ctx),
                "`mojito.not` negates a condition, not {}",
                ty.disp(ctx)
            );
        }
        Ok(())
    }
}

/// `mojito.operator_call`: the binary operator its `mojito_operator_call`
/// names applied to its two operands through the resolved method.
#[pliron_op(
    name = "mojito.operator_call",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<2>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct OperatorCallOp;

impl OperatorCallOp {
    /// `gap`'s operator applied to `lhs` and `rhs`, typed `result`.
    pub fn new(
        ctx: &mut Context,
        gap: OperatorCallAttr,
        lhs: Value,
        rhs: Value,
        result: TypeHandle,
    ) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![lhs, rhs], 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_OPERATOR_CALL.clone(), gap);
        op
    }

    /// The operator, its resolved method, and its bound.
    pub fn gap(&self, ctx: &Context) -> Option<OperatorCallAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<OperatorCallAttr>(&ATTR_KEY_MOJITO_OPERATOR_CALL)
            .cloned()
    }
}

/// A call of a method: it may do anything, as MIR's `binary` row says of
/// an operator method.
#[op_interface_impl]
impl ScalarEffects for OperatorCallOp {
    fn effects(&self) -> Effects {
        Effects::ANY
    }
}

#[op_interface_impl]
impl SideEffects for OperatorCallOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        true
    }
}

/// The op names a binary operator and the method it resolved to (OC1).
impl Verify for OperatorCallOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(gap) = self.gap(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`mojito.operator_call` carries its `mojito_operator_call`"
            );
        };
        let known = mojito_ast::ast::InfixOp::ALL
            .iter()
            .any(|op| op.symbol() == gap.operator);
        if !known || gap.resolved.is_empty() {
            return verify_err!(
                self.loc(ctx),
                "`mojito.operator_call` names a binary operator and its resolved method, not `{}` and `{}`",
                gap.operator,
                gap.resolved
            );
        }
        Ok(())
    }
}
