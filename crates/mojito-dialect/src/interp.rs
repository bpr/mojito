//! Upstream's interpreter dialect (`InterpreterAttrs.td`): the attributes
//! the compile-time interpreter's memory model names.
//!
//! [`UninitMemAttr`] is `#interp.uninitmem`, the value of a promoted slot no
//! store reached, which a `kgen.param_constant` materializes
//! ([`crate::kgen::constant::Constant::uninit_mem`]).
//! [`StoreToMemAttr`] is `#interp.store_to_mem`, a value a compile-time call is
//! passed by reference.

use std::fmt;

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, attr_interface_impl, pliron_attr,
};
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use crate::bytecode::expressions;
use crate::display::{PrinterContext, print_call, write_parameter};
use crate::kgen::param::ParamKey;
use crate::kgen::param::error::ParamError;
use crate::kgen::param::param_op::OperationPlace;
use crate::kgen::param::unary::{UnaryOperation, unary_operations, verify_result};
use crate::kgen::types::PointerType;
use crate::lit::types::RefType;
use crate::types::isa;

/// `#interp.uninitmem : T`: uninitialized memory of type `T`.
///
/// It may be loaded and stored but never turned into a concrete value. Its type is
/// its one parameter, as upstream's `AttributeSelfTypeParameter` is.
#[pliron_attr(name = "interp.uninitmem", format = "`<` $ty `>`", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct UninitMemAttr {
    pub ty: TypeHandle,
}

#[attr_interface_impl]
impl TypedAttrInterface for UninitMemAttr {
    fn get_type(&self, _ctx: &Context) -> TypeHandle {
        self.ty
    }
}

/// `#interp.store_to_mem`: a reference to `value` stored in compile-time memory,
/// which a compile-time call passes at a `ref` parameter, as upstream's `apply`
/// does (`apply(f, store_to_mem(v))`).
///
/// Over a constant it is the frozen reference
/// ([`PayloadValue::StoreToMem`](crate::kgen::param::value::PayloadValue)).
#[pliron_attr(name = "interp.store_to_mem", format = "`<` $value `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct StoreToMemAttr {
    pub value: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for StoreToMemAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let holds = isa::<RefType>(ctx, self.ty) || isa::<PointerType>(ctx, self.ty);
        verify_result(ctx, "interp.store_to_mem", self.ty, "a reference's", holds)
    }
}

impl UnaryOperation for StoreToMemAttr {
    const IS_TYPED_APART: bool = false;

    fn place(&self) -> OperationPlace {
        OperationPlace::StoreToMem
    }

    fn operand(&self) -> ParamKey {
        self.value
    }

    fn result_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }

    fn at_type(&self, ty: TypeHandle) -> Self {
        Self { ty, ..self.clone() }
    }

    fn fold(
        &self,
        ctx: &Context,
        operand: ParamKey,
        _: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        Self::get(ctx, operand)
    }

    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result {
        // A reference shows as its referent, as the pin spells the call that
        // passes it (`bc(String("ab"))`).
        print_call(f, parent, |f| {
            write_parameter(f, printer, self.value, parent)
        })
    }
}

unary_operations!(StoreToMemAttr);

expressions! {
    0x80 StoreToMemAttr { value, ty },
}
