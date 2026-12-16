//! The legality check refuses the first illegal op, value type, or
//! attribute by name, and passes a legal module.

use pliron::attribute::Attribute;
use pliron::builtin::attributes::StringAttr;
use pliron::builtin::ops::FuncOp;
use pliron::builtin::types::{FunctionType, IntegerType, Signedness};
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::TypeHandle;

use super::{AttrContainer, DialectLegality, check_dialect_legality};
use crate::hlcf::ops::{ReturnOp, new_op};
use crate::mojito::cast::UnrealizedConversionCastOp;

/// Ops and types of `dialects` alone, and no attribute named `illegal`.
struct Only(&'static [&'static str]);

impl DialectLegality for Only {
    fn is_op_legal(&self, ctx: &Context, op: Ptr<Operation>) -> bool {
        let dialect = Operation::get_opid(op, ctx).dialect;
        self.0.contains(&dialect.to_string().as_str())
    }

    fn is_type_legal(&self, ctx: &Context, ty: TypeHandle) -> bool {
        let dialect = ty.deref(ctx).get_type_id().dialect;
        self.0.contains(&dialect.to_string().as_str())
    }

    fn is_attr_legal(
        &self,
        _ctx: &Context,
        _container: AttrContainer,
        name: &Identifier,
        _attr: &dyn Attribute,
    ) -> bool {
        name.to_string() != "illegal"
    }
}

/// A `builtin.func` taking one `i64`, its body empty.
fn function(ctx: &mut Context) -> FuncOp {
    crate::register(ctx).unwrap();
    let int = IntegerType::get(ctx, 64, Signedness::Signless).into();
    let ty = FunctionType::get(ctx, vec![int], Vec::new());
    FuncOp::new(ctx, Identifier::try_from("f").unwrap(), ty)
}

fn refusal(ctx: &Context, legality: &Only, func: FuncOp) -> String {
    check_dialect_legality(ctx, legality, func.get_operation())
        .unwrap_err()
        .err
        .to_string()
}

#[test]
fn a_legal_function_passes() {
    let ctx = &mut Context::new();
    let func = function(ctx);
    check_dialect_legality(ctx, &Only(&["builtin"]), func.get_operation()).unwrap();
}

#[test]
fn an_illegal_op_is_refused_by_name() {
    let ctx = &mut Context::new();
    let func = function(ctx);
    let ret: ReturnOp = new_op(ctx, Vec::new(), Vec::new(), 0);
    ret.get_operation()
        .insert_at_back(func.get_entry_block(ctx), ctx);
    assert_eq!(
        refusal(ctx, &Only(&["builtin"]), func),
        "operation hlcf.return is not allowed"
    );
}

#[test]
fn an_illegal_result_type_is_refused() {
    let ctx = &mut Context::new();
    let func = function(ctx);
    let argument = func.get_entry_block(ctx).deref(ctx).get_argument(0);
    let none = crate::kgen::types::NoneType::get(ctx).into();
    let cast = UnrealizedConversionCastOp::new(ctx, vec![argument], vec![none]);
    cast.get_operation()
        .insert_at_back(func.get_entry_block(ctx), ctx);
    let message = refusal(ctx, &Only(&["builtin", "mojito"]), func);
    assert!(
        message.ends_with("has type kgen.none , which is not allowed"),
        "{message}"
    );
}

#[test]
fn an_illegal_block_argument_type_is_refused() {
    let ctx = &mut Context::new();
    crate::register(ctx).unwrap();
    let none = crate::kgen::types::NoneType::get(ctx).into();
    let ty = FunctionType::get(ctx, vec![none], Vec::new());
    let func = FuncOp::new(ctx, Identifier::try_from("f").unwrap(), ty);
    let message = refusal(ctx, &Only(&["builtin"]), func);
    assert!(
        message.ends_with("has type kgen.none , which is not allowed"),
        "{message}"
    );
}

#[test]
fn an_illegal_attribute_is_refused() {
    let ctx = &mut Context::new();
    let func = function(ctx);
    func.get_operation().deref_mut(ctx).attributes.set(
        Identifier::try_from("illegal").unwrap(),
        StringAttr::new("x".to_string()),
    );
    assert_eq!(
        refusal(ctx, &Only(&["builtin"]), func),
        "attribute illegal = builtin.string \"x\" is not allowed"
    );
}
