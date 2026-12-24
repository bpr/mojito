//! Gaps of the aggregate ops.
//!
//! - `mojito.field_get` ([`FieldGetOp`]) reads a struct's field by name,
//!   MIR's `field.get`. Upstream's `kgen.struct.extract` takes the field's
//!   index into the struct `LowerLIT` lowers, and a read through a
//!   reference is a `pop.load` of a `kgen.struct.gep`; MIR names the field
//!   alone.
//! - `mojito.closure_make` ([`ClosureMakeOp`]) builds a non-escaping
//!   closure from a lifted function and the addresses of its captured
//!   places, MIR's `closure.make`. Upstream builds the closure's context
//!   with a `kgen.struct.create` of those addresses beside the function's
//!   symbol.
//! - `mojito_index_form` is a `kgen.struct_extract` index's MIR constant
//!   form, where its value alone reads as another
//!   ([`crate::mojito::constant::ConstFormAttr`]).

use pliron::builtin::attributes::StringAttr;
use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface, OneResultInterface,
};
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{op_interface_impl, pliron_op};
use pliron::op::Op;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_ir::effects::Effects;
use mojito_ir::fold as rules;
use mojito_types::types::literal_struct_elements;

use crate::effects::{MemoryEffectsInterface, side_effects};
use crate::fold::{FoldAdaptor, FoldInterface, FoldResult, defined_by};
use crate::hlcf::ops::new_op;
use crate::kgen::aggregate::StructCreateOp;
use crate::kgen::call::verify::verify_closure;
use crate::kgen::call::{ATTR_KEY_CALLEE, FuncSymbolAttr};
use crate::kgen::types::{FuncType, GeneratorType, ParamType, PointerType, StructType};
use crate::lit::types::{RefType, StructType as NominalStructType};
use crate::types::read;

pliron::dict_key!(
    /// The key of the constant form of a `kgen.struct_extract`'s, a
    /// `pop.array_get`'s, or a `pop.array_replace`'s index
    /// ([`crate::mojito::constant::ConstFormAttr`]).
    ATTR_KEY_MOJITO_INDEX_FORM,
    "mojito_index_form"
);
pliron::dict_key!(
    /// The key of a `mojito.field_get`'s field name ([`StringAttr`]).
    ATTR_KEY_FIELD,
    "field"
);

/// `mojito.field_get`: the field its name names of the struct its operand
/// is, or of the one a `!lit.ref` operand refers to.
#[pliron_op(
    name = "mojito.field_get",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct FieldGetOp;

impl FieldGetOp {
    /// Field `field` of `base`, typed `result`.
    pub fn new(ctx: &mut Context, base: Value, field: &str, result: TypeHandle) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![base], 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_FIELD.clone(), StringAttr::new(field.to_string()));
        op
    }

    /// The field's name.
    pub fn field(&self, ctx: &Context) -> Option<String> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<StringAttr>(&ATTR_KEY_FIELD)
            .map(|field| String::from(field.clone()))
    }

    /// What the read may do, by MIR's `field.get` core row
    /// (`EffectRule::FieldRead`): nothing of a value, and a read through a
    /// reference.
    pub fn effects(&self, ctx: &Context) -> Effects {
        if read::<RefType>(ctx, self.get_operand(ctx).get_type(ctx)).is_some() {
            Effects::READS
        } else {
            Effects::PURE
        }
    }
}

#[op_interface_impl]
impl SideEffects for FieldGetOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// `StructExtractOp::fold`: the field of a constant struct, or the operand a
/// struct was created of. An owned operand, which the creation reads too, is
/// given only when the creation goes with this read.
#[op_interface_impl]
impl FoldInterface for FieldGetOp {
    fn fold(&self, ctx: &Context, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
        let (base, field) = (self.get_operand(ctx), self.field(ctx)?);
        let container = adaptor.held(ctx, base)?;
        if container.constant.is_some() {
            let dest = adaptor.ty(ctx, self.get_result(ctx))?;
            return rules::field_get(&container.operand(), &field, &dest, adaptor.declarations())
                .map(FoldResult::Constant);
        }
        let created = defined_by::<StructCreateOp>(ctx, base)?;
        if literal_struct_elements(&container.ty).is_some() {
            return None;
        }
        let position = adaptor
            .declarations()
            .field_position(&container.ty, &field)?;
        let operand = created
            .get_operation()
            .deref(ctx)
            .operands()
            .nth(position)?;
        (adaptor.shared(ctx, operand) || base.num_uses(ctx) == 1)
            .then(|| adaptor.forward(ctx, operand))
            .flatten()
    }
}

/// The op carries a field name, and reads a struct: a nominal
/// `!lit.struct`, a `!kgen.struct`, or a `!kgen.param` an instance makes
/// one, held or referred to by a `!lit.ref`.
impl Verify for FieldGetOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if self.field(ctx).is_none_or(|field| field.is_empty()) {
            return verify_err!(self.loc(ctx), "`mojito.field_get` carries its `field`");
        }
        let base = self.get_operand(ctx).get_type(ctx);
        let read_struct = read::<RefType>(ctx, base).map_or(base, |reference| reference.referent);
        let structured = read::<NominalStructType>(ctx, read_struct).is_some()
            || read::<StructType>(ctx, read_struct).is_some()
            || read::<ParamType>(ctx, read_struct).is_some();
        if !structured {
            return verify_err!(
                self.loc(ctx),
                "`mojito.field_get` reads a field of a struct, not of {}",
                base.disp(ctx)
            );
        }
        Ok(())
    }
}

/// `mojito.closure_make`: a closure of its `callee`, a lifted function,
/// over the addresses of its captured places, its operands.
#[pliron_op(
    name = "mojito.closure_make",
    format,
    interfaces = [NRegionsInterface<0>, NResultsInterface<1>, OneResultInterface]
)]
pub struct ClosureMakeOp;

impl ClosureMakeOp {
    /// The closure of `callee` over `captured`, typed `result`.
    pub fn new(
        ctx: &mut Context,
        callee: FuncSymbolAttr,
        captured: Vec<Value>,
        result: TypeHandle,
    ) -> Self {
        let op: Self = new_op(ctx, vec![result], captured, 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_CALLEE.clone(), callee);
        op
    }

    /// The lifted function and the compile-time arguments bound to it.
    pub fn callee(&self, ctx: &Context) -> Option<FuncSymbolAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<FuncSymbolAttr>(&ATTR_KEY_CALLEE)
            .cloned()
    }

    /// Make the closure one of `callee`.
    pub fn set_callee(&self, ctx: &Context, callee: FuncSymbolAttr) {
        self.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_CALLEE.clone(), callee);
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for ClosureMakeOp {
    fn core_mnemonic(&self) -> &'static str {
        "closure.make"
    }
}

#[op_interface_impl]
impl SideEffects for ClosureMakeOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        side_effects(self.effects())
    }
}

/// MIR's `closure.make` rule, over the types: the op names its function,
/// yields a callable, and captures addresses, which its function's signature
/// takes ([`verify_closure`]). Whether the function is the module's is [`crate::kgen::call::verify_symbol_uses`]'s.
impl Verify for ClosureMakeOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(callee) = self.callee(ctx) else {
            return verify_err!(self.loc(ctx), "`mojito.closure_make` carries its `callee`");
        };
        let result = self.result_type(ctx);
        if read::<FuncType>(ctx, result).is_none() && read::<GeneratorType>(ctx, result).is_none() {
            return verify_err!(
                self.loc(ctx),
                "`mojito.closure_make` yields a `!kgen.func` or a `!kgen.generator`, not {}",
                result.disp(ctx)
            );
        }
        for (index, captured) in self.get_operation().deref(ctx).operands().enumerate() {
            let ty = captured.get_type(ctx);
            if read::<PointerType>(ctx, ty).is_none() && read::<RefType>(ctx, ty).is_none() {
                return verify_err!(
                    self.loc(ctx),
                    "`mojito.closure_make`'s capture {index} is a {}, not an address",
                    ty.disp(ctx)
                );
            }
        }
        verify_closure(ctx, *self, &callee)
    }
}
