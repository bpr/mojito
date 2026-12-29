//! Upstream's interpreter dialect (`InterpreterAttrs.td`): the attributes
//! the compile-time interpreter's memory model names.
//!
//! [`UninitMemAttr`] is `#interp.uninitmem`, the value of a promoted slot no
//! store reached, which a `kgen.param_constant` materializes
//! ([`crate::kgen::constant::Constant::uninit_mem`]).

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, attr_interface_impl, pliron_attr,
};
use pliron::r#type::TypeHandle;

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
