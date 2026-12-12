//! The construction gaps: a hand-built MIR body MIR's verifier accepts
//! round-trips with every construction form, each op is kept, and each
//! malformed op is refused with its diagnostic.

use pliron::builtin::attributes::{StringAttr, TypeAttr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::r#type::Typed;

use mojito_mir::mir::{MirInstr, MirParamArg, MirProgram, MirTerm, Reg};
use mojito_types::param_expr::{ParamId, ParamRef};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{ParamDecl, Ty, TyKind};

use super::{
    ATTR_KEY_MOJITO_TYPE_CONSTRUCT, OptionalElement, TypeConstructExprOp, TypeConstructOp,
};
use crate::kgen::call::tests::{body, crosses, declaration, first, invalid, module, program};
use crate::lit::structs::ATTR_KEY_TYPE;
use crate::mojito::call::{OptionalParam, PayloadParamArg};
use crate::types::import_type;

fn binder() -> ParamRef {
    ParamRef {
        id: ParamId::new("f", 0),
        name: "T".into(),
    }
}

fn param() -> Ty {
    TyKind::Param {
        binder: binder(),
        bounds: vec!["Copyable".to_string(), "Defaultable".to_string()],
        callable_bound: None,
        trait_param: None,
    }
    .into()
}

fn nominal() -> Ty {
    Ty::new(TyKind::Struct(SymbolRef::new("S"), Vec::new()))
}

fn construct(dest: u32, kwargs: &[(&str, u32)]) -> MirInstr {
    MirInstr::ConstructTypeParam {
        dest: Reg(dest),
        param: binder(),
        kwargs: kwargs
            .iter()
            .map(|(name, reg)| ((*name).to_string(), Reg(*reg)))
            .collect(),
        element: None,
    }
}

fn construct_expr(dest: u32, ty: Ty) -> MirInstr {
    MirInstr::ConstructType {
        dest: Reg(dest),
        ty,
    }
}

/// `f[T: Copyable & Defaultable](%r0: Int, %r1: T) -> Int` over
/// `defined`, holding `instrs`, returning `%r0`.
fn constructions(defined: &[(u32, Ty)], instrs: Vec<MirInstr>) -> MirProgram {
    let mut f = declaration("f", &[Ty::int(), param()], Ty::int());
    f.param_decls = vec![ParamDecl::Type {
        id: binder().id,
        name: "T".to_string(),
        bounds: vec!["Copyable".to_string(), "Defaultable".to_string()],
        trait_param: None,
        callable_bound: None,
        default: None,
        infer_only: false,
        keyword_only: false,
        variadic: false,
        constraints: Vec::new(),
    }];
    program(
        body(
            &[(0, Ty::int()), (1, param())],
            defined,
            instrs,
            MirTerm::Return(Some(Reg(0))),
        ),
        vec![f],
    )
}

/// Every construction form: `T()` at its parameter, `T(copy=x)`, `T()`
/// at a struct, and a default construction of a struct.
fn every_form() -> MirProgram {
    constructions(
        &[(2, param()), (3, param()), (4, nominal()), (5, nominal())],
        vec![
            construct(2, &[]),
            construct(3, &[("copy", 1)]),
            construct(4, &[]),
            construct_expr(5, nominal()),
        ],
    )
}

#[test]
fn every_construction_form_round_trips() {
    crosses(&every_form());
}

/// Each construction runs an initializer, so each is kept.
#[test]
fn each_op_is_kept() {
    let (ctx, imported) = module(&every_form());
    let root = imported.get_operation();
    let construct =
        Operation::get_op::<TypeConstructOp>(first::<TypeConstructOp>(&ctx, root).unwrap(), &ctx);
    assert!(construct.unwrap().has_self_side_effects(&ctx));
    let construct_expr = Operation::get_op::<TypeConstructExprOp>(
        first::<TypeConstructExprOp>(&ctx, root).unwrap(),
        &ctx,
    );
    assert!(construct_expr.unwrap().has_self_side_effects(&ctx));
}

/// TC1.
#[test]
fn a_construction_without_its_attribute_is_refused() {
    let (ctx, module) = module(&every_form());
    let op = first::<TypeConstructOp>(&ctx, module.get_operation()).unwrap();
    op.deref_mut(&ctx).attributes.set(
        ATTR_KEY_MOJITO_TYPE_CONSTRUCT.clone(),
        StringAttr::new("T".to_string()),
    );
    invalid(
        &ctx,
        module,
        "`mojito.type_construct` carries its `mojito_type_construct`",
    );
}

/// TC2.
#[test]
fn a_construction_missing_a_keyword_argument_is_refused() {
    let (ctx, module) = module(&every_form());
    let op = first::<TypeConstructOp>(&ctx, module.get_operation()).unwrap();
    let mut attr = Operation::get_op::<TypeConstructOp>(op, &ctx)
        .unwrap()
        .construct(&ctx)
        .unwrap();
    attr.keywords.push("copy".to_string());
    op.deref_mut(&ctx)
        .attributes
        .set(ATTR_KEY_MOJITO_TYPE_CONSTRUCT.clone(), attr);
    invalid(
        &ctx,
        module,
        "`mojito.type_construct` expected 1 operands, one per keyword and the element's register, but got 0",
    );
}

/// The first `T()` replaced by an element construction whose element
/// holds a register when `value`, and an index expression when `expr`,
/// passing `keywords`.
fn element_edit(
    value: bool,
    expr: bool,
    keywords: &[&str],
) -> (pliron::context::Context, pliron::builtin::ops::ModuleOp) {
    let (mut ctx, module) = module(&every_form());
    let op = first::<TypeConstructOp>(&ctx, module.get_operation()).unwrap();
    let mut attr = Operation::get_op::<TypeConstructOp>(op, &ctx)
        .unwrap()
        .construct(&ctx)
        .unwrap();
    attr.keywords = keywords.iter().map(ToString::to_string).collect();
    let expr = if expr {
        let index = mojito_types::param_expr::ParamContext::detached()
            .constant(mojito_types::ct::CtValue::Int(0))
            .unwrap();
        OptionalParam::Some(crate::kgen::param::import_key(&ctx, &index).unwrap())
    } else {
        OptionalParam::Absent
    };
    attr.element = OptionalElement::Some(PayloadParamArg {
        name: crate::mojito::OptionalName::Absent,
        value,
        expr,
    });
    let result = op.deref(&ctx).get_result(0).get_type(&ctx);
    let operands = op.deref(&ctx).operands().collect();
    TypeConstructOp::new(&mut ctx, attr, operands, result)
        .get_operation()
        .insert_after(&ctx, op);
    Operation::erase(op, &mut ctx);
    (ctx, module)
}

/// TC3.
#[test]
fn an_element_construction_naming_no_index_is_refused() {
    let (ctx, module) = element_edit(false, false, &[]);
    invalid(&ctx, module, "of an element of `T` names no index");
}

/// TC4.
#[test]
fn an_element_construction_passing_keywords_is_refused() {
    let (ctx, module) = keyword_element();
    invalid(
        &ctx,
        module,
        "of an element of `T` passes keyword arguments",
    );
}

/// The element construction of the `T(copy=x)` construction, keeping its
/// keyword.
fn keyword_element() -> (pliron::context::Context, pliron::builtin::ops::ModuleOp) {
    let (ctx, module) = module(&every_form());
    let root = module.get_operation();
    let block = first::<TypeConstructOp>(&ctx, root)
        .unwrap()
        .deref(&ctx)
        .get_parent_block()
        .unwrap();
    let keyword = pliron::linked_list::ContainsLinkedList::iter(&*block.deref(&ctx), &ctx)
        .find(|op| {
            Operation::get_op::<TypeConstructOp>(*op, &ctx)
                .and_then(|op| op.construct(&ctx))
                .is_some_and(|attr| !attr.keywords.is_empty())
        })
        .unwrap();
    let mut attr = Operation::get_op::<TypeConstructOp>(keyword, &ctx)
        .unwrap()
        .construct(&ctx)
        .unwrap();
    let index = mojito_types::param_expr::ParamContext::detached()
        .constant(mojito_types::ct::CtValue::Int(0))
        .unwrap();
    attr.element = OptionalElement::Some(PayloadParamArg {
        name: crate::mojito::OptionalName::Absent,
        value: false,
        expr: OptionalParam::Some(crate::kgen::param::import_key(&ctx, &index).unwrap()),
    });
    keyword
        .deref_mut(&ctx)
        .attributes
        .set(ATTR_KEY_MOJITO_TYPE_CONSTRUCT.clone(), attr);
    (ctx, module)
}

/// TC5: an element construction yields a pack element's type.
#[test]
fn an_element_construction_of_a_parameter_is_refused() {
    let (ctx, module) = element_edit(false, true, &[]);
    invalid(&ctx, module, "of an element of `T` yields");
}

/// TC5: any other construction yields its binder's `kgen.param` or a
/// struct.
#[test]
fn a_construction_of_an_int_is_refused() {
    let program = constructions(&[(2, Ty::int())], vec![construct(2, &[])]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`mojito.type_construct` of `T` yields");
}

/// TE1.
#[test]
fn a_construction_without_its_type_is_refused() {
    let (ctx, module) = module(&every_form());
    let op = first::<TypeConstructExprOp>(&ctx, module.get_operation()).unwrap();
    op.deref_mut(&ctx)
        .attributes
        .set(ATTR_KEY_TYPE.clone(), StringAttr::new("S".to_string()));
    invalid(
        &ctx,
        module,
        "`mojito.type_construct_expr` carries its `type`",
    );
}

/// TE2.
#[test]
fn a_construction_of_another_type_is_refused() {
    let (ctx, module) = module(&every_form());
    let op = first::<TypeConstructExprOp>(&ctx, module.get_operation()).unwrap();
    let int = import_type(&ctx, &Ty::int()).unwrap();
    op.deref_mut(&ctx)
        .attributes
        .set(ATTR_KEY_TYPE.clone(), TypeAttr::new(int));
    invalid(&ctx, module, "`mojito.type_construct_expr` of");
}

/// MIR's verifier refuses an element construction with no element
/// register before the dialect sees it, so a register-held element
/// crosses by import alone.
#[test]
fn an_element_register_crosses() {
    let program = constructions(
        &[(2, nominal())],
        vec![MirInstr::ConstructTypeParam {
            dest: Reg(2),
            param: binder(),
            kwargs: Vec::new(),
            element: Some(MirParamArg {
                name: Some("i".to_string()),
                value: Some(Reg(0)),
                expr: None,
            }),
        }],
    );
    let (ctx, module) = module(&program);
    let op = first::<TypeConstructOp>(&ctx, module.get_operation()).unwrap();
    assert_eq!(op.deref(&ctx).get_num_operands(), 1);
    invalid(&ctx, module, "not a pack element");
}
