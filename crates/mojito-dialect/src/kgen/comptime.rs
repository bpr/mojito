//! Upstream KGEN's compile-time ops (`KGENOps.td`): `kgen.rebind` and
//! `kgen.param.assert`.
//!
//! - `kgen.rebind` ([`RebindOp`]) is MIR's `value.rebind`: its operand
//!   read at its result's type. Upstream declares it `Pure` and verifies
//!   nothing of the two types; elaboration fails an instance where they
//!   differ, as MIR's elaborator does.
//! - `kgen.param_assert` ([`ParamAssertOp`]) is MIR's `comptime.assert`,
//!   upstream's `kgen.param.assert` (Pliron's op names are identifiers).
//!   Its `cond` is an `hlcf.comptime_if` condition's attribute
//!   ([`import_const`]), and its `message` a constant typed `!kgen.string`
//!   ([`import_constant`]). Three gaps ride on it: an absent `message`,
//!   which upstream's op requires and MIR leaves out when the source
//!   spells none; a message parameter typed `StaticString` or `String`,
//!   where upstream takes its `!kgen.string`; and `mojito_spliced`, whether
//!   a call graph pass spliced the assertion in with its callee's body,
//!   which decides whether a `comptime if` arm judges it.

use pliron::builtin::attributes::UnitAttr;
use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface, OneResultInterface,
};
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{op_interface_impl, pliron_op};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::value::Value;
use pliron::verify_err;

use mojito_mir::mir::fold::is_true;
use mojito_types::types::{TyKind, is_nominal_string, is_stdlib_string_span_struct};

use super::constant::{
    Constant, ConstantAttr, constant_of, export_const, import_const, import_constant, set_constant,
};
use super::param::ParamAttr;
use super::types::StringType;
use crate::fold::{Canonicalize, FoldAdaptor};
use crate::hlcf::ops::{is_condition, new_op};
use crate::types::{ExportContext, export_type, read};

pliron::dict_key!(
    /// The key of a `kgen.param_assert`'s condition ([`ParamAttr`]).
    ATTR_KEY_COND,
    "cond"
);
pliron::dict_key!(
    /// The key of a `kgen.param_assert`'s message ([`ConstantAttr`]).
    ATTR_KEY_MESSAGE,
    "message"
);
pliron::dict_key!(
    /// The key of the constant form of a `kgen.param_assert`'s message
    /// ([`crate::mojito::constant::ConstFormAttr`]).
    ATTR_KEY_MOJITO_MESSAGE_FORM,
    "mojito_message_form"
);
pliron::dict_key!(
    /// The key of the `mojito_spliced` gap ([`UnitAttr`]), present when a
    /// call graph pass spliced the assertion in with its callee's body.
    ATTR_KEY_MOJITO_SPLICED,
    "mojito_spliced"
);

/// `kgen.rebind`: its operand, read at its result's type.
#[pliron_op(
    name = "kgen.rebind",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ],
    verifier = "succ"
)]
pub struct RebindOp;

impl RebindOp {
    /// `value` rebound to `result`.
    pub fn new(ctx: &mut Context, value: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![value], 0)
    }
}

/// Upstream's op is `Pure`.
#[op_interface_impl]
impl SideEffects for RebindOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        false
    }
}

/// `kgen.param.assert`: fail elaboration with `message` where `cond` does
/// not hold.
#[pliron_op(
    name = "kgen.param_assert",
    format,
    interfaces = [NRegionsInterface<0>, NOpdsInterface<0>, NResultsInterface<0>]
)]
pub struct ParamAssertOp;

impl ParamAssertOp {
    /// The assertion of `cond`, failing with `message`; `spliced` when a
    /// call graph pass spliced it in with its callee's body.
    pub fn new(
        ctx: &mut Context,
        cond: ParamAttr,
        message: Option<Constant>,
        spliced: bool,
    ) -> Self {
        let op: Self = new_op(ctx, Vec::new(), Vec::new(), 0);
        let operation = op.get_operation();
        if let Some(message) = message {
            set_constant(
                ctx,
                operation,
                &ATTR_KEY_MESSAGE,
                &ATTR_KEY_MOJITO_MESSAGE_FORM,
                message,
            );
        }
        let attributes = &mut operation.deref_mut(ctx).attributes;
        attributes.set(ATTR_KEY_COND.clone(), cond);
        if spliced {
            attributes.set(ATTR_KEY_MOJITO_SPLICED.clone(), UnitAttr::new());
        }
        op
    }

    /// The condition; `None` when it is no `kgen.param_expr`.
    pub fn cond(&self, ctx: &Context) -> Option<ParamAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<ParamAttr>(&ATTR_KEY_COND)
            .cloned()
    }

    /// The message and its form gap; `None` when the source spells none.
    pub fn message(&self, ctx: &Context) -> Option<Constant> {
        constant_of(
            ctx,
            self.get_operation(),
            &ATTR_KEY_MESSAGE,
            &ATTR_KEY_MOJITO_MESSAGE_FORM,
        )
    }

    /// Whether a call graph pass spliced the assertion in.
    pub fn spliced(&self, ctx: &Context) -> bool {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<UnitAttr>(&ATTR_KEY_MOJITO_SPLICED)
            .is_some()
    }
}

/// Upstream's op is not `Pure`: it fails the instance where its condition
/// does not hold.
#[op_interface_impl]
impl SideEffects for ParamAssertOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        true
    }
}

/// `ParamAssertOp::canonicalize`: an assertion of `True` goes. A false one
/// stays for the elaborator to diagnose.
impl Canonicalize for ParamAssertOp {
    fn canonicalize(&self, ctx: &mut Context, adaptor: &FoldAdaptor<'_>) -> Result<bool> {
        let Some(cond) = self.cond(ctx) else {
            return Ok(false);
        };
        let holds = is_true(&export_const(ctx, adaptor.params(), &cond)?);
        if holds {
            Operation::erase(self.get_operation(), ctx);
        }
        Ok(holds)
    }
}

/// PA1 to PA3: upstream's `AttrOfType<BoolScalar>` condition (or MIR's
/// `Bool`, as an `hlcf.comptime_if`'s is), and its
/// `AttrOfType<KGEN_StringType>` message, when present ([`is_message`]).
impl Verify for ParamAssertOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(cond) = self.cond(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.param_assert` carries a `kgen.param_expr` `cond`"
            );
        };
        let ty = pliron::builtin::attr_interfaces::TypedAttrInterface::get_type(&cond, ctx);
        if !is_condition(ctx, ty) {
            return verify_err!(
                self.loc(ctx),
                "`kgen.param_assert`'s `cond` is a `!kgen.scalar<bool>` typed attribute, not {}",
                ty.disp(ctx)
            );
        }
        let present = self
            .get_operation()
            .deref(ctx)
            .attributes
            .0
            .contains_key(&ATTR_KEY_MESSAGE);
        let message = match self.message(ctx).map(|message| message.value) {
            None if present => None,
            None => return Ok(()),
            Some(ConstantAttr::UninitMem(_)) => None,
            Some(ConstantAttr::Param(message)) => Some(message),
        };
        let Some(message) = message else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.param_assert`'s `message` is a `kgen.param_expr`"
            );
        };
        let ty = pliron::builtin::attr_interfaces::TypedAttrInterface::get_type(&message, ctx);
        if !is_message(ctx, ty) {
            return verify_err!(
                self.loc(ctx),
                "`kgen.param_assert`'s `message` is a `!kgen.string` typed attribute, not {}",
                ty.disp(ctx)
            );
        }
        Ok(())
    }
}

/// Whether `ty` types an assertion's message: upstream's `!kgen.string`,
/// or, as a gap, the `StaticString` or `String` a message parameter is,
/// where upstream's parser takes its `!kgen.string` (`_get_kgen_string`).
fn is_message(ctx: &Context, ty: TypeHandle) -> bool {
    if read::<StringType>(ctx, ty).is_some() {
        return true;
    }
    export_type(ctx, &ExportContext::default(), ty).is_ok_and(|ty| {
        is_nominal_string(&ty)
            || matches!(ty.kind(), TyKind::Struct(name, _) if is_stdlib_string_span_struct(name))
    })
}

/// The condition and message attributes of MIR's `comptime.assert` of
/// `value` with `message`.
pub fn import_assertion(
    ctx: &Context,
    value: &mojito_mir::mir::Const,
    message: Option<&mojito_mir::mir::Const>,
) -> Result<(ParamAttr, Option<Constant>)> {
    let message = message
        .map(|message| import_constant(ctx, message, StringType::get(ctx).into()))
        .transpose()?;
    Ok((import_const(ctx, value)?, message))
}

#[cfg(test)]
mod tests;
