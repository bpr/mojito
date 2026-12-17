//! MLIR's `index` dialect ops, which upstream's library spells over the
//! builtin `index` type through `__mlir_op`.
//!
//! They are `index.add`, `index.sub`, `index.mul`, `index.divs`,
//! `index.and`, and `index.shrs`, each over operands and a result of
//! `index` (`SameOperandsAndResultType`), and `index.cmp`, a compare under
//! its `#index.cmp_predicate` into an `i1`. MIR keeps the arithmetic as a
//! `binary` over `index` registers and an unsigned compare as a `pop` of
//! `ult`, `ule`, `ugt`, or `uge`. Each is `Pure` but `index.divs`, which
//! may trap on a zero divisor ([`ScalarEffects`]).

use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneResultInterface,
    SameOperandsAndResultType, SameOperandsType, SameResultsType,
};
use pliron::builtin::types::{IntegerType, Signedness};

use crate::mojito::IndexType;
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, format, op_interface_impl,
    pliron_attr, pliron_op,
};
use pliron::op::Op;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_mir::mir::core::Effects;
use mojito_types::mlir::CmpPredicate;

use crate::fold::{FoldAdaptor, FoldInterface, FoldResult};
use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::new_op;
use crate::pop::scalar::{ATTR_KEY_PRED, ScalarEffects, operator_folds};

/// `#index.cmp_predicate<p>`: an `index.cmp`'s predicate, a signed
/// (`slt`) or unsigned (`ult`) ordering, or an equality.
#[pliron_attr(name = "index.cmp_predicate", format = "`<` $0 `>`", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct CmpPredicateAttr(pub PayloadIndexPred);

/// An `#index.cmp_predicate`'s predicate.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadIndexPred {
    Eq,
    Ne,
    Slt,
    Sle,
    Sgt,
    Sge,
    Ult,
    Ule,
    Ugt,
    Uge,
}

impl PayloadIndexPred {
    /// The predicate of `predicate`, whose ordering over `index` is
    /// signed unless it names an unsigned one.
    pub const fn import(predicate: CmpPredicate) -> Self {
        match predicate {
            CmpPredicate::Eq => Self::Eq,
            CmpPredicate::Ne => Self::Ne,
            CmpPredicate::Lt => Self::Slt,
            CmpPredicate::Le => Self::Sle,
            CmpPredicate::Gt => Self::Sgt,
            CmpPredicate::Ge => Self::Sge,
            CmpPredicate::Ult => Self::Ult,
            CmpPredicate::Ule => Self::Ule,
            CmpPredicate::Ugt => Self::Ugt,
            CmpPredicate::Uge => Self::Uge,
        }
    }

    /// The predicate this payload stands for.
    pub const fn export(self) -> CmpPredicate {
        match self {
            Self::Eq => CmpPredicate::Eq,
            Self::Ne => CmpPredicate::Ne,
            Self::Slt => CmpPredicate::Lt,
            Self::Sle => CmpPredicate::Le,
            Self::Sgt => CmpPredicate::Gt,
            Self::Sge => CmpPredicate::Ge,
            Self::Ult => CmpPredicate::Ult,
            Self::Ule => CmpPredicate::Ule,
            Self::Ugt => CmpPredicate::Ugt,
            Self::Uge => CmpPredicate::Uge,
        }
    }
}

/// Declare a binary `index` op over `index` operands and result.
macro_rules! index_op {
    ($(#[$doc:meta])* $op:ident, $name:tt, effects: $effects:expr) => {
        $(#[$doc])*
        #[pliron_op(
            name = $name,
            format,
            interfaces = [
                NRegionsInterface<0>,
                NOpdsInterface<2>,
                NResultsInterface<1>,
                OneResultInterface,
                SameOperandsType,
                SameResultsType,
                SameOperandsAndResultType
            ]
        )]
        pub struct $op;

        impl $op {
            /// The op over `lhs` and `rhs`, typed `result`.
            pub fn new(ctx: &mut Context, lhs: Value, rhs: Value, result: TypeHandle) -> Self {
                new_op(ctx, vec![result], vec![lhs, rhs], 0)
            }
        }

        #[op_interface_impl]
        impl ScalarEffects for $op {
            fn effects(&self) -> Effects {
                $effects
            }
        }

        #[op_interface_impl]
        impl SideEffects for $op {
            fn has_side_effects(&self, _ctx: &Context) -> bool {
                false
            }
        }

        /// The operands and result are `index` (IX1).
        impl Verify for $op {
            fn verify(&self, ctx: &Context) -> Result<()> {
                let ty = self.result_type(ctx);
                if !ty.deref(ctx).is::<IndexType>() {
                    return verify_err!(
                        self.loc(ctx),
                        "`{}` computes an `index`, not {}",
                        op_name(ctx, self.get_operation()),
                        ty.disp(ctx)
                    );
                }
                Ok(())
            }
        }
    };
}

index_op!(
    /// `index.add`: the sum.
    AddOp, "index.add", effects: Effects::PURE
);
index_op!(
    /// `index.sub`: the difference.
    SubOp, "index.sub", effects: Effects::PURE
);
index_op!(
    /// `index.mul`: the product.
    MulOp, "index.mul", effects: Effects::PURE
);
index_op!(
    /// `index.divs`: the signed quotient, truncated.
    DivSOp, "index.divs", effects: Effects::MAY_TRAP
);
index_op!(
    /// `index.and`: the bitwise and.
    AndOp, "index.and", effects: Effects::PURE
);
index_op!(
    /// `index.shrs`: the arithmetic shift right.
    ShrSOp, "index.shrs", effects: Effects::PURE
);

/// `index.cmp`: its two `index` operands compared under its `pred`, into
/// an `i1`.
#[pliron_op(
    name = "index.cmp",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<2>,
        NResultsInterface<1>,
        OneResultInterface,
        SameOperandsType
    ]
)]
pub struct CmpOp;

impl CmpOp {
    /// The compare of `lhs` and `rhs` under `predicate`, typed `result`.
    pub fn new(
        ctx: &mut Context,
        predicate: PayloadIndexPred,
        lhs: Value,
        rhs: Value,
        result: TypeHandle,
    ) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![lhs, rhs], 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_PRED.clone(), CmpPredicateAttr(predicate));
        op
    }

    /// The predicate.
    pub fn predicate(&self, ctx: &Context) -> Option<PayloadIndexPred> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<CmpPredicateAttr>(&ATTR_KEY_PRED)
            .map(|pred| pred.0)
    }
}

operator_folds!(AddOp, SubOp, MulOp, DivSOp, AndOp, ShrSOp, CmpOp);

#[op_interface_impl]
impl ScalarEffects for CmpOp {
    fn effects(&self) -> Effects {
        Effects::PURE
    }
}

#[op_interface_impl]
impl SideEffects for CmpOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        false
    }
}

/// MLIR's `index.cmp`: it carries its `pred` (IC1), compares `index`
/// operands (IC2), and yields an `i1` (IC3).
impl Verify for CmpOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if self.predicate(ctx).is_none() {
            return verify_err!(self.loc(ctx), "`index.cmp` carries its `pred`");
        }
        let operand = self.get_operation().deref(ctx).get_operand(0).get_type(ctx);
        if !operand.deref(ctx).is::<IndexType>() {
            return verify_err!(
                self.loc(ctx),
                "`index.cmp` compares `index` operands, not {}",
                operand.disp(ctx)
            );
        }
        let result: TypeHandle = self.result_type(ctx);
        if result != IntegerType::get(ctx, 1, Signedness::Signless).into() {
            return verify_err!(
                self.loc(ctx),
                "`index.cmp` yields an `i1`, not {}",
                result.disp(ctx)
            );
        }
        Ok(())
    }
}
