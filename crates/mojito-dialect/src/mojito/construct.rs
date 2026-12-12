//! Gaps of the compile-time constructions: MIR's `type.construct` and
//! `type.construct_expr`.
//!
//! Upstream has no op for either: `T()` over a type parameter, and `FT()`
//! over a type a parameter expression denotes, are `kgen.call`s of the
//! initializer the checker selected, through the bound's witness. MIR
//! keeps each as an instruction the elaborator writes per instance as the
//! closed type's construction, so the dialect does too:
//!
//! - `mojito.type_construct` ([`TypeConstructOp`]) is `type.construct`,
//!   its binder, keywords, and pack element the `mojito_type_construct`
//!   attribute ([`TypeConstructAttr`]), its operands the keyword arguments
//!   in order; a pack element's index is its expression alone, as a call's
//!   compile-time arguments are attributes;
//! - `mojito.type_construct_expr` ([`TypeConstructExprOp`]) is
//!   `type.construct_expr`, its type the `type` attribute.
//!
//! Each runs an initializer, so each may do anything and is kept.

use pliron::builtin::attributes::TypeAttr;
use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneResultInterface,
};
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

use mojito_types::param_expr::ParamContext;
use mojito_types::types::TyKind;

use super::call::PayloadParamArg;
use crate::hlcf::ops::new_op;
use crate::kgen::param::PayloadBinder;
use crate::lit::structs::ATTR_KEY_TYPE;
use crate::types::export_type;

pliron::dict_key!(
    /// The key of a `mojito.type_construct`'s [`TypeConstructAttr`].
    ATTR_KEY_MOJITO_TYPE_CONSTRUCT,
    "mojito_type_construct"
);

/// `mojito.type_construct<param, [keywords], element>`: what a
/// `mojito.type_construct` constructs.
///
/// - `param`: the type parameter, a type pack when `element` is present.
/// - `keywords`: the selected initializer's keyword, one per keyword
///   argument operand (`T(copy=x)`).
/// - `element`: for `Ts[i]()`, the compile-time argument naming the pack
///   element by its index's expression; it holds no run-time register.
#[pliron_attr(
    name = "mojito.type_construct",
    format = "`<` $param `, [` vec($keywords, CharSpace(`,`)) `], ` $element `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct TypeConstructAttr {
    pub param: PayloadBinder,
    pub keywords: Vec<String>,
    pub element: OptionalElement,
}

/// A pack element's compile-time argument, if any.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum OptionalElement {
    Absent,
    Some(PayloadParamArg),
}

/// `mojito.type_construct`: the concrete type reified for its type
/// parameter, built through the initializer the checker selected.
#[pliron_op(
    name = "mojito.type_construct",
    format,
    interfaces = [NRegionsInterface<0>, NResultsInterface<1>, OneResultInterface]
)]
pub struct TypeConstructOp;

impl TypeConstructOp {
    /// The construction `attr` describes, passing `operands`, typed
    /// `result`.
    pub fn new(
        ctx: &mut Context,
        attr: TypeConstructAttr,
        operands: Vec<Value>,
        result: TypeHandle,
    ) -> Self {
        let op: Self = new_op(ctx, vec![result], operands, 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_TYPE_CONSTRUCT.clone(), attr);
        op
    }

    /// What the op constructs; `None` without its attribute.
    pub fn construct(&self, ctx: &Context) -> Option<TypeConstructAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<TypeConstructAttr>(&ATTR_KEY_MOJITO_TYPE_CONSTRUCT)
            .cloned()
    }
}

#[op_interface_impl]
impl SideEffects for TypeConstructOp {
    fn has_self_side_effects(&self, _ctx: &Context) -> bool {
        true
    }
}

/// TC1 to TC5, MIR's `type.construct` rules: the op carries its
/// attribute and passes one operand per keyword; an element construction
/// names its index by its expression alone, passes no keyword,
/// and yields a pack element's dependent type; any other yields its
/// binder's `kgen.param` or a struct.
impl Verify for TypeConstructOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(attr) = self.construct(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`mojito.type_construct` carries its `mojito_type_construct`"
            );
        };
        let element = match &attr.element {
            OptionalElement::Some(element) => Some(element),
            OptionalElement::Absent => None,
        };
        if element.is_some_and(|element| element.value) {
            return verify_err!(
                self.loc(ctx),
                "`mojito.type_construct` of a pack element holds a run-time index register"
            );
        }
        let expected = attr.keywords.len();
        let found = self.get_operation().deref(ctx).get_num_operands();
        if found != expected {
            return verify_err!(
                self.loc(ctx),
                "`mojito.type_construct` expected {expected} operands, one per keyword, but got {found}"
            );
        }
        let param = attr.param.reference()?;
        let result = self.result_type(ctx);
        let ty = export_type(ctx, &ParamContext::detached(), result)?;
        if let Some(element) = element {
            if matches!(element.expr, super::call::OptionalParam::Absent) {
                return verify_err!(
                    self.loc(ctx),
                    "`mojito.type_construct` of an element of `{}` names no index",
                    param.name
                );
            }

            if !attr.keywords.is_empty() {
                return verify_err!(
                    self.loc(ctx),
                    "`mojito.type_construct` of an element of `{}` passes keyword arguments",
                    param.name
                );
            }
            if !matches!(ty.kind(), TyKind::Dependent(dependent) if dependent.pack_element().is_some())
            {
                return verify_err!(
                    self.loc(ctx),
                    "`mojito.type_construct` of an element of `{}` yields {}, not a pack element",
                    param.name,
                    result.disp(ctx)
                );
            }
            return Ok(());
        }
        if !matches!(ty.kind(), TyKind::Param { binder, .. } if *binder == param)
            && !ty.kind().is_non_simd_struct()
        {
            return verify_err!(
                self.loc(ctx),
                "`mojito.type_construct` of `{}` yields {}, neither its `kgen.param` nor a struct",
                param.name,
                result.disp(ctx)
            );
        }
        Ok(())
    }
}

/// `mojito.type_construct_expr`: the type its `type` attribute names,
/// built through the `Defaultable` initializer the checker proved of it.
#[pliron_op(
    name = "mojito.type_construct_expr",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<0>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct TypeConstructExprOp;

impl TypeConstructExprOp {
    /// The default construction of `ty`, typed `result`.
    pub fn new(ctx: &mut Context, ty: TypeHandle, result: TypeHandle) -> Self {
        let op: Self = new_op(ctx, vec![result], Vec::new(), 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_TYPE.clone(), TypeAttr::new(ty));
        op
    }

    /// The type constructed; `None` without its `type`.
    pub fn ty(&self, ctx: &Context) -> Option<TypeHandle> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<TypeAttr>(&ATTR_KEY_TYPE)
            .map(|ty| ty.get_type(ctx))
    }
}

#[op_interface_impl]
impl SideEffects for TypeConstructExprOp {
    fn has_self_side_effects(&self, _ctx: &Context) -> bool {
        true
    }
}

/// TE1 and TE2, MIR's `type.construct_expr` rules: the op carries its
/// `type`, and yields it.
impl Verify for TypeConstructExprOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(ty) = self.ty(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`mojito.type_construct_expr` carries its `type`"
            );
        };
        let result = self.result_type(ctx);
        if result != ty {
            return verify_err!(
                self.loc(ctx),
                "`mojito.type_construct_expr` of {} yields {}",
                ty.disp(ctx),
                result.disp(ctx)
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
