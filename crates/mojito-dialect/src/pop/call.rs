//! Upstream POP's foreign calls (`POPOps.td`): `pop.external_call` and
//! `pop.call_llvm_intrinsic`.
//!
//! - `pop.external_call` ([`ExternalCallOp`]) is MIR's `external_call`:
//!   a call of the C function its `func`, a `!kgen.string` constant, names
//!   over its operands. MIR's callee is a row of the closed libc table,
//!   which gives the C prototype upstream's optional `numFixedArgs` and
//!   argument attributes spell, so the op carries neither.
//! - `pop.call_llvm_intrinsic` ([`CallLlvmIntrinsicOp`]) is MIR's
//!   `llvm.intrinsic`: a call of the intrinsic its `intrin` names, under
//!   its `hasSideEffects` flag, a closed one upstream's `i1` and a
//!   template's a constant, its `expandPackOperandIdx` MIR's `spread`.
//!
//! Each yields at most one result, upstream's `Optional<AnyType>`, and
//! none when MIR's call has no destination.

use pliron::builtin::attributes::IntegerAttr;
use pliron::builtin::op_interfaces::NRegionsInterface;
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{op_interface_impl, pliron_op};
use pliron::input_err_noloc;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::uniqued_any::Uniqued;
use pliron::utils::apint::APInt;
use pliron::value::Value;
use pliron::verify_err;

use mojito_ir::Const;
use mojito_ir::effects::Effects;
use mojito_types::ct::CtValue;
use mojito_types::ffi;
use mojito_types::types::is_symbolic;

use super::memory::index_attr;
use crate::effects::{MemoryEffectsInterface, side_effects};
use crate::hlcf::ops::new_op;
use crate::kgen::constant::{
    Constant, ConstantAttr, constant_of, export_constant, import_constant, replace_constant,
};
use crate::kgen::param::value::{export_value, import_value};
use crate::kgen::param::{ParamAttr, ParamPayload, PayloadNode};
use crate::kgen::types::{StringType, StructType};
use crate::mojito::foreign::{ATTR_KEY_MOJITO_HAS_SIDE_EFFECTS_FORM, ATTR_KEY_MOJITO_INTRIN_FORM};
use crate::types::{ExportContext, export_type, read};

pliron::dict_key!(
    /// The key of a `pop.external_call`'s callee, a `!kgen.string`
    /// constant ([`ParamAttr`]).
    ATTR_KEY_FUNC,
    "func"
);
pliron::dict_key!(
    /// The key of a `pop.call_llvm_intrinsic`'s intrinsic name, a constant
    /// typed `!kgen.string` ([`ConstantAttr`]).
    ATTR_KEY_INTRIN,
    "intrin"
);
pliron::dict_key!(
    /// The key of a `pop.call_llvm_intrinsic`'s side-effect flag: an `i1`
    /// [`IntegerAttr`] when closed, else a constant ([`ConstantAttr`]).
    ATTR_KEY_HAS_SIDE_EFFECTS,
    "hasSideEffects"
);
pliron::dict_key!(
    /// The key of a `pop.call_llvm_intrinsic`'s pack operand position
    /// ([`IntegerAttr`], `index`).
    ATTR_KEY_EXPAND_PACK_OPERAND_IDX,
    "expandPackOperandIdx"
);

/// `pop.external_call`: a call of the C function `func` names over its
/// operands, yielding its result, if any.
#[pliron_op(name = "pop.external_call", format, interfaces = [NRegionsInterface<0>])]
pub struct ExternalCallOp;

impl ExternalCallOp {
    /// The call of `symbol` over `args`, yielding `results`.
    pub fn new(
        ctx: &mut Context,
        symbol: &str,
        args: Vec<Value>,
        results: Vec<TypeHandle>,
    ) -> Result<Self> {
        let func = ParamAttr(Uniqued::new(
            ctx,
            ParamPayload {
                ty: StringType::get(ctx).into(),
                node: PayloadNode::Constant(import_value(
                    ctx,
                    &CtValue::KgenString(symbol.to_string()),
                )?),
            },
        ));
        let op: Self = new_op(ctx, results, args, 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_FUNC.clone(), func);
        Ok(op)
    }

    /// The C function the call names.
    pub fn callee(&self, ctx: &Context) -> Result<String> {
        let operation = self.get_operation().deref(ctx);
        let func = operation.attributes.get::<ParamAttr>(&ATTR_KEY_FUNC);
        let value = func.and_then(|func| match &func.payload(ctx).node {
            PayloadNode::Constant(value) => Some(value.clone()),
            _ => None,
        });
        match value.map(|value| export_value(ctx, &ExportContext::default(), &value)) {
            Some(Ok(CtValue::KgenString(symbol))) => Ok(symbol),
            _ => input_err_noloc!("a `pop.external_call` names its callee by a `!kgen.string`"),
        }
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for ExternalCallOp {
    fn core_mnemonic(&self) -> &'static str {
        "external_call"
    }
}

#[op_interface_impl]
impl SideEffects for ExternalCallOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        side_effects(self.effects())
    }
}

/// Upstream's `AttrOfType<KGEN_StringType>` callee, a closed name (EC1),
/// and its `Optional<AnyType>` result (EC2).
///
/// The callee is one of [`ffi::CALLEES`], at its prototype's arity, and
/// yields a value when its prototype returns one, each operand and the value
/// of a type its prototype takes there once the type is closed. The table is
/// Mojito's own: upstream's `ExternalCallOp::verify` lets the linker decide
/// the symbol.
impl Verify for ExternalCallOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Ok(symbol) = self.callee(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`pop.external_call` names its callee by a `!kgen.string` `func`"
            );
        };
        verify_optional_result(self, ctx)?;
        let Some(row) = ffi::callee(&symbol) else {
            return verify_err!(
                self.loc(ctx),
                "`pop.external_call` of `{symbol}`, which is not in the libc table"
            );
        };
        let (count, results) = {
            let operation = self.get_operation().deref(ctx);
            (operation.get_num_operands(), operation.get_num_results())
        };
        let (min, max) = row.arity();
        if !(min..=max).contains(&count) {
            return verify_err!(
                self.loc(ctx),
                "`pop.external_call` of `{symbol}` passes {count} arguments"
            );
        }
        if (row.ret == ffi::CType::Void) != (results == 0) {
            return verify_err!(
                self.loc(ctx),
                "`pop.external_call` of `{symbol}` yields {results} results, unlike its prototype"
            );
        }
        let params = ExportContext::default();
        let operation = self.get_operation().deref(ctx);
        for (index, operand) in operation.operands().enumerate() {
            let ty = export_type(ctx, &params, operand.get_type(ctx))?;
            if let Some(kind) = row.param(index)
                && !is_symbolic(&ty)
                && !ffi::accepts_arg(kind, &ty)
            {
                return verify_err!(
                    self.loc(ctx),
                    "`pop.external_call` of `{symbol}` passes {ty} as argument {}, where it \
                     takes {}",
                    index + 1,
                    kind.describe()
                );
            }
        }
        for result in operation.results() {
            let ty = export_type(ctx, &params, result.get_type(ctx))?;
            if !is_symbolic(&ty) && !ffi::accepts_ret(row.ret, &ty) {
                return verify_err!(
                    self.loc(ctx),
                    "`pop.external_call` of `{symbol}` returns {}, not {ty}",
                    row.ret.describe()
                );
            }
        }
        Ok(())
    }
}

/// `pop.call_llvm_intrinsic`: a call of the LLVM intrinsic `intrin` names
/// over its operands, yielding its result, if any.
#[pliron_op(
    name = "pop.call_llvm_intrinsic",
    format,
    interfaces = [NRegionsInterface<0>]
)]
pub struct CallLlvmIntrinsicOp;

impl CallLlvmIntrinsicOp {
    /// The call of `intrinsic` over `args`, yielding `results`, with the
    /// side-effect flag `has_side_effect`, spreading operand `spread`.
    pub fn new(
        ctx: &mut Context,
        (intrinsic, has_side_effect): (&Const, &Const),
        args: Vec<Value>,
        results: Vec<TypeHandle>,
        spread: Option<usize>,
    ) -> Result<Self> {
        let op: Self = new_op(ctx, results, args, 0);
        op.set_intrinsic(ctx, intrinsic)?;
        op.set_side_effect(ctx, has_side_effect)?;
        if let Some(position) = spread {
            let pack = index_attr(ctx, position as u64);
            op.get_operation()
                .deref_mut(ctx)
                .attributes
                .set(ATTR_KEY_EXPAND_PACK_OPERAND_IDX.clone(), pack);
        }
        Ok(op)
    }

    /// Set the intrinsic's name to `intrinsic`, a `!kgen.string` constant.
    ///
    /// # Errors
    ///
    /// A constant that does not import as a `!kgen.string`.
    pub fn set_intrinsic(&self, ctx: &Context, intrinsic: &Const) -> Result<()> {
        let intrinsic = import_constant(ctx, intrinsic, StringType::get(ctx).into())?;
        replace_constant(
            ctx,
            self.get_operation(),
            &ATTR_KEY_INTRIN,
            &ATTR_KEY_MOJITO_INTRIN_FORM,
            intrinsic,
        );
        Ok(())
    }

    /// Set the side-effect flag to `has_side_effect`: an `i1` attribute
    /// when it is a closed `Bool`, else the constant.
    ///
    /// # Errors
    ///
    /// A constant that does not import as an `i1`.
    pub fn set_side_effect(&self, ctx: &Context, has_side_effect: &Const) -> Result<()> {
        let operation = self.get_operation();
        let i1 = IntegerType::get(ctx, 1, Signedness::Signless);
        let Const::Value(CtValue::Bool(flag)) = has_side_effect else {
            let constant = import_constant(ctx, has_side_effect, i1.into())?;
            replace_constant(
                ctx,
                operation,
                &ATTR_KEY_HAS_SIDE_EFFECTS,
                &ATTR_KEY_MOJITO_HAS_SIDE_EFFECTS_FORM,
                constant,
            );
            return Ok(());
        };
        let flag = IntegerAttr::new(
            i1,
            APInt::from_u64(u64::from(*flag), std::num::NonZero::<usize>::MIN),
        );
        let attributes = &mut operation.deref_mut(ctx).attributes;
        attributes.0.remove(&ATTR_KEY_MOJITO_HAS_SIDE_EFFECTS_FORM);
        attributes.set(ATTR_KEY_HAS_SIDE_EFFECTS.clone(), flag);
        Ok(())
    }

    /// The intrinsic's name.
    pub fn intrinsic(&self, ctx: &Context) -> Option<Constant> {
        constant_of(
            ctx,
            self.get_operation(),
            &ATTR_KEY_INTRIN,
            &ATTR_KEY_MOJITO_INTRIN_FORM,
        )
    }

    /// The closed side-effect flag, if it is one: the `i1` attribute, or a
    /// constant expression a binding closed, as a splice of std's
    /// `llvm_intrinsic` binds its `has_side_effect` parameter.
    pub fn known_side_effect(&self, ctx: &Context) -> Option<bool> {
        self.flag(ctx).or_else(|| {
            let constant = constant_of(
                ctx,
                self.get_operation(),
                &ATTR_KEY_HAS_SIDE_EFFECTS,
                &ATTR_KEY_MOJITO_HAS_SIDE_EFFECTS_FORM,
            )?;
            match export_constant(ctx, &ExportContext::default(), &constant).ok()? {
                Const::Value(CtValue::Bool(flag)) | Const::Bool(flag) => Some(flag),
                _ => None,
            }
        })
    }

    /// The side-effect flag as the constant MIR spells.
    pub fn has_side_effect(&self, ctx: &Context, params: &ExportContext) -> Result<Const> {
        if let Some(flag) = self.flag(ctx) {
            return Ok(Const::Value(CtValue::Bool(flag)));
        }
        let Some(constant) = constant_of(
            ctx,
            self.get_operation(),
            &ATTR_KEY_HAS_SIDE_EFFECTS,
            &ATTR_KEY_MOJITO_HAS_SIDE_EFFECTS_FORM,
        ) else {
            return input_err_noloc!("a `pop.call_llvm_intrinsic` carries its `hasSideEffects`");
        };
        export_constant(ctx, params, &constant)
    }

    /// The operand the call spreads as its elements.
    pub fn spread(&self, ctx: &Context) -> Option<usize> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<IntegerAttr>(&ATTR_KEY_EXPAND_PACK_OPERAND_IDX)
            .and_then(|position| usize::try_from(position.value().to_u64()).ok())
    }

    /// Pass `elements` in place of the operand the call spreads, and spread
    /// none, as upstream's `getCallLikeOperands` expands the
    /// `expandPackOperandIdx` operand; a call spreading none is left alone.
    pub fn expand_pack_operand(&self, ctx: &Context, elements: &[Value]) {
        let Some(position) = self.spread(ctx) else {
            return;
        };
        let op = self.get_operation();
        Operation::remove_operand(op, ctx, position);
        for (offset, element) in elements.iter().enumerate() {
            Operation::insert_operand(op, ctx, position + offset, *element);
        }
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_EXPAND_PACK_OPERAND_IDX);
    }

    /// What the call may do: trap alone when its flag is closed false,
    /// anything otherwise, as MIR's `llvm.intrinsic` row says.
    pub fn effects(&self, ctx: &Context) -> Effects {
        if self.known_side_effect(ctx) == Some(false) {
            Effects::MAY_TRAP
        } else {
            Effects::ANY
        }
    }

    /// The flag, when it is the `i1` attribute.
    fn flag(self, ctx: &Context) -> Option<bool> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<IntegerAttr>(&ATTR_KEY_HAS_SIDE_EFFECTS)
            .map(|flag| flag.value().to_u64() != 0)
    }
}

#[op_interface_impl]
impl SideEffects for CallLlvmIntrinsicOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// Upstream's `AttrOfType<KGEN_StringType>` name (LI1), its
/// `AttrOfType<I1>` side-effect flag (LI2), `verifyPackOperand` (LI3,
/// LI4), and its `Optional<AnyType>` result (LI5).
impl Verify for CallLlvmIntrinsicOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let named = self.intrinsic(ctx).is_some_and(|name| {
            matches!(name.value, ConstantAttr::Param(_))
                && name.value.ty(ctx) == StringType::get(ctx).into()
        });
        if !named {
            return verify_err!(
                self.loc(ctx),
                "`pop.call_llvm_intrinsic` names its intrinsic by a `!kgen.string` `intrin`"
            );
        }
        let flagged = self.known_side_effect(ctx).is_some()
            || constant_of(
                ctx,
                self.get_operation(),
                &ATTR_KEY_HAS_SIDE_EFFECTS,
                &ATTR_KEY_MOJITO_HAS_SIDE_EFFECTS_FORM,
            )
            .is_some();
        if !flagged {
            return verify_err!(
                self.loc(ctx),
                "`pop.call_llvm_intrinsic` carries its `hasSideEffects`"
            );
        }
        if let Some(index) = self.spread(ctx) {
            let operation = self.get_operation().deref(ctx);
            let count = operation.get_num_operands();
            if index >= count {
                return verify_err!(
                    self.loc(ctx),
                    "`pop.call_llvm_intrinsic`'s 'expandPackOperandIdx' {index} is out of range \
                     for {count} operands"
                );
            }
            let pack = operation.get_operand(index).get_type(ctx);
            if read::<StructType>(ctx, pack).is_none() {
                return verify_err!(
                    self.loc(ctx),
                    "`pop.call_llvm_intrinsic`'s 'expandPackOperandIdx' must refer to an operand \
                     of '!kgen.struct' type, found {}",
                    pack.disp(ctx)
                );
            }
        }
        verify_optional_result(self, ctx)
    }
}

/// The op yields at most one result.
fn verify_optional_result(op: &dyn Op, ctx: &Context) -> Result<()> {
    let operation: Ptr<Operation> = op.get_operation();
    let count = operation.deref(ctx).get_num_results();
    if count > 1 {
        return verify_err!(
            op.loc(ctx),
            "`{}` yields at most one result, not {count}",
            crate::hlcf::interfaces::op_name(ctx, operation)
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests;
