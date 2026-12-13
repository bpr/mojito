//! The gap of MIR's destruction of an element of compiler-private
//! `Pointer` storage.
//!
//! `mojito.pointer_destroy` ([`PointerDestroyOp`]) is MIR's
//! `pointer.destroy`: the death of one element of a collection's
//! compiler-private `Pointer` storage, naming its `__deinit__`, where
//! upstream's `destroy_pointee` is a library body in which destructor
//! insertion calls the `__del__`. Its member is a lifecycle op's
//! ([`crate::mojito::lifecycle`]). It has no core row, so it may do
//! anything; whether its member is its element's destructor stays MIR's
//! verifier's (`verify_lifecycle_symbol`), as MIR's declarations decide it.
//!
//! A subscript has no op here: MIR lowering names it as the call of its
//! accessor (`mir::call_subscript_accessors`), as upstream's `a[i]` and
//! `a[i] = v` are `kgen.call`s of `__getitem__` and `__setitem__`.

use pliron::builtin::attributes::TypeAttr;
use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneResultInterface,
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

use mojito_types::origin::Mutability;
use mojito_types::param_expr::ParamContext;
use mojito_types::types::{Ty, TyKind};

use super::lifecycle::{member, set_member, verify_member};
use crate::hlcf::ops::new_op;
use crate::kgen::call::FuncSymbolAttr;
use crate::types::{export_type, import_type};

pliron::dict_key!(
    /// The key of a `mojito.pointer_destroy`'s element type
    /// ([`TypeAttr`]).
    ATTR_KEY_ELEMENT,
    "element"
);

/// `mojito.pointer_destroy`: the death of the element at its index
/// operand of the compiler-private `Pointer` storage its operand 0
/// addresses, running the `__deinit__` its `callee` names, if any.
#[pliron_op(
    name = "mojito.pointer_destroy",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<2>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct PointerDestroyOp;

impl PointerDestroyOp {
    /// The death of `pointer`'s element `element` at `index`, running
    /// `destructor`, typed `result`.
    pub fn new(
        ctx: &mut Context,
        pointer: Value,
        index: Value,
        element: TypeHandle,
        destructor: Option<FuncSymbolAttr>,
        result: TypeHandle,
    ) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![pointer, index], 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_ELEMENT.clone(), TypeAttr::new(element));
        set_member(ctx, op.get_operation(), destructor);
        op
    }

    /// The type of the element the op destroys.
    pub fn element(&self, ctx: &Context) -> Option<TypeHandle> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<TypeAttr>(&ATTR_KEY_ELEMENT)
            .map(|element| element.get_type(ctx))
    }

    /// The `__deinit__` the op runs.
    pub fn destructor(&self, ctx: &Context) -> Option<FuncSymbolAttr> {
        member(ctx, self.get_operation())
    }
}

#[op_interface_impl]
impl SideEffects for PointerDestroyOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        true
    }
}

/// PD1: the op carries its element type. PD2: its operand 0 is a mutable
/// `Pointer` or `!lit.ref` of that element, as `LowerLIT` lowers both.
/// PD3: its index is an `Int`, and its result `None`. PD4: its member, as
/// a lifecycle op's ([`verify_member`]).
impl Verify for PointerDestroyOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_member(ctx, self.get_operation())?;
        let Some(element) = self.element(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`mojito.pointer_destroy` carries its `element` type"
            );
        };
        let op = self.get_operation().deref(ctx);
        let address = op.get_operand(0).get_type(ctx);
        let index = op.get_operand(1).get_type(ctx);
        let result = op.get_result(0).get_type(ctx);
        drop(op);
        if !mutable_storage_of(ctx, address, element) {
            return verify_err!(
                self.loc(ctx),
                "`mojito.pointer_destroy` destroys a {} through a mutable `Pointer` or `!lit.ref` of it, not {}",
                element.disp(ctx),
                address.disp(ctx)
            );
        }
        if import_type(ctx, &Ty::int()).ok() != Some(index)
            || import_type(ctx, &Ty::none()).ok() != Some(result)
        {
            return verify_err!(
                self.loc(ctx),
                "`mojito.pointer_destroy` takes an `Int` index and yields `None`, not {} and {}",
                index.disp(ctx),
                result.disp(ctx)
            );
        }
        Ok(())
    }
}

/// Whether `address` is a `Pointer` or `!lit.ref` not known immutable,
/// addressing `element` as `LowerLIT` lowers both, as MIR's storage
/// destroy reads it.
fn mutable_storage_of(ctx: &Context, address: TypeHandle, element: TypeHandle) -> bool {
    let params = ParamContext::detached();
    let (Ok(address), Ok(element)) = (
        export_type(ctx, &params, address),
        export_type(ctx, &params, element),
    ) else {
        return false;
    };
    let reference = match address.kind() {
        TyKind::Ref(reference) => Some(reference.clone()),
        kind => kind.pointer_lit_ref(),
    };
    reference.is_some_and(|reference| {
        reference.mutability != Mutability::Immutable
            && mojito_mir::mir::verify::accessible_as(&reference.referent, &element)
    })
}

#[cfg(test)]
mod tests;
