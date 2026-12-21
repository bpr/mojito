//! The constant ops: hand-built MIR bodies MIR's verifier accepts
//! round-trip with every `Const` form, each malformed op is refused with
//! its diagnostic, and each shape export would not give back is refused on
//! import.

use pliron::builtin::attributes::StringAttr;
use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_common::literal::{FloatLiteral, IntLiteral};
use mojito_common::token::SourceSpan;
use mojito_ir::{Const, Reg};
use mojito_mir::mir::{MirInstr, MirProgram, MirTerm};
use mojito_types::ct::CtValue;
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::param_expr::{MetaTy, ParamContext, ParamExpr, ParamId, ReflectQuery};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{AddressSpaceSlot, Ty, TyArg, TyKind, kgen_simd_ty, nominal_type};

use super::{
    ATTR_KEY_INLINE_COUNT, ATTR_KEY_VALUE, IsRunInComptimeInterpreterOp, ParamConstantOp,
    SourceLocOp,
};
use crate::kgen::call::tests::{
    body, crosses, declaration, declared_body, effects_cross, first, func_ty, invalid, module,
    program, refused, three, value_param,
};
use crate::mojito::constant::{
    ATTR_KEY_MOJITO_CONST_FORM, ATTR_KEY_MOJITO_SOURCE_SITES, ConstFormAttr, LiteralMaterializeOp,
    PayloadConstForm, StoreToMemOp,
};
use crate::types::ExportContext;

/// `f() = %r<ret>` over `defined`, holding `instrs`, beside `callees`,
/// which declare `f` returning `%r<ret>`'s type unless they declare it.
fn constants(
    defined: &[(u32, Ty)],
    instrs: Vec<MirInstr>,
    ret: u32,
    mut callees: Vec<mojito_checked::declaration::FunctionDeclaration>,
) -> MirProgram {
    let function = body(&[], defined, instrs, MirTerm::Return(Some(Reg(ret))));
    if !callees.iter().any(|callee| callee.lowered_name == "f") {
        let mut declared = declared_body("f", &function);
        declared.ret_ty = function
            .reg_types
            .get(&ret)
            .cloned()
            .unwrap_or_else(Ty::none);
        callees.push(declared);
    }
    program(function, callees)
}

fn constant(dest: u32, k: Const) -> MirInstr {
    MirInstr::Const { dest: Reg(dest), k }
}

fn kgen_string() -> Ty {
    Ty::new(TyKind::KgenString)
}

fn index() -> Ty {
    Ty::new(TyKind::Index)
}

fn function_ty() -> Ty {
    Ty::new(TyKind::Func(Box::new(func_ty(vec![Ty::int()], Ty::int()))))
}

/// A constant of every closed form, each a register of its own: `%r0`
/// holds the `Int` the body returns.
fn every_form() -> MirProgram {
    let forms = [
        (Const::Int(7), Ty::int()),
        (
            Const::Float(f64::from_bits(0x7ff8_0000_0000_0001)),
            Ty::float64(),
        ),
        (Const::IntLiteral(IntLiteral::from(-12_i64)), Ty::int()),
        (Const::FloatLiteral(FloatLiteral::from(2.5)), Ty::float64()),
        (Const::Bool(true), Ty::bool()),
        (Const::Str("text".into()), Ty::int()),
        (Const::Function(SymbolRef::new("g")), function_ty()),
        (
            Const::FunctionInstance {
                function: SymbolRef::new("g"),
                arguments: vec![three()],
                receiver: None,
            },
            function_ty(),
        ),
        (
            Const::FunctionInstance {
                function: SymbolRef::new("g"),
                arguments: vec![three()],
                receiver: Some(Ty::int()),
            },
            function_ty(),
        ),
        (
            Const::FunctionInstance {
                function: SymbolRef::new("g"),
                arguments: Vec::new(),
                receiver: None,
            },
            function_ty(),
        ),
        (Const::Dtype(Dtype::Float32), Ty::int()),
        (Const::None, Ty::none_type()),
        (Const::Value(CtValue::Index(4)), index()),
        (Const::Value(CtValue::KgenString("k".into())), kgen_string()),
        (
            Const::Param(
                ParamContext::detached()
                    .constant(CtValue::Int(5))
                    .expect("a constant"),
            ),
            Ty::int(),
        ),
        (Const::UninitMem, Ty::int()),
    ];
    let defined: Vec<(u32, Ty)> = forms
        .iter()
        .enumerate()
        .map(|(reg, (_, ty))| (reg as u32, ty.clone()))
        .collect();
    let instrs = forms
        .into_iter()
        .enumerate()
        .map(|(reg, (k, _))| constant(reg as u32, k))
        .collect();
    constants(
        &defined,
        instrs,
        0,
        vec![declaration("g", &[Ty::int()], Ty::int())],
    )
}

/// `f[n: Int]() = n`, read as a run-time value.
fn symbolic() -> MirProgram {
    let n = ParamContext::detached().decl_ref(ParamId::new("f", 0), "n", MetaTy::int());
    let mut f = declaration("f", &[], Ty::int());
    f.param_decls = vec![value_param("f")];
    constants(
        &[(0, Ty::int())],
        vec![constant(0, Const::Param(n))],
        0,
        vec![f],
    )
}

/// `Array[String, count]`.
fn string_array(count: ParamExpr) -> Ty {
    Ty::new(TyKind::Struct(
        SymbolRef::new(LangItem::Array.linked()),
        vec![
            TyArg::Ty(nominal_type(LangItem::String.linked(), Vec::new())),
            TyArg::Val(count),
        ],
    ))
}

/// A reflected field-name list read at the `Array` it materializes as:
/// a closed one, a tuple of names, and a symbolic one, a `field_names()`
/// query sized by its `field_count()`.
fn name_lists() -> MirProgram {
    let params = ParamContext::detached();
    let names = params
        .constant(CtValue::Tuple(vec![
            CtValue::Str("x".into()),
            CtValue::Str("y".into()),
        ]))
        .expect("a constant");
    let subject = params.type_shape(Ty::int());
    let query = params.reflect_query(&subject, ReflectQuery::FieldNames);
    let count = params.reflect_query(&subject, ReflectQuery::FieldCount);
    let two = params.constant(CtValue::Int(2)).expect("a constant");
    constants(
        &[(0, string_array(two)), (1, string_array(count))],
        vec![
            constant(0, Const::Param(names)),
            constant(1, Const::Param(query)),
        ],
        0,
        Vec::new(),
    )
}

fn int_storage() -> Ty {
    kgen_simd_ty(Dtype::Int, 1)
}

fn reference() -> Ty {
    Ty::new(TyKind::Ref(RefTy {
        referent: Ty::int(),
        origin: Origin::Untracked { mutable: false },
        mutability: Mutability::Immutable,
        address_space: AddressSpaceSlot::Known(0),
    }))
}

fn location_tuple() -> Ty {
    nominal_type("Tuple", vec![index(), index(), kgen_string()])
}

/// A literal materialized, a value stored to compile-time memory, the
/// interpreter test, and a source location, returning the scalar.
fn the_rest() -> MirProgram {
    let five = IntLiteral::from(5_i64);
    let site = |start| SourceSpan::new(Some("probe.mojo".into()), (start, start + 3));
    constants(
        &[
            (0, Ty::int_literal_of(&five)),
            (1, int_storage()),
            (2, Ty::int()),
            (3, reference()),
            (4, Ty::bool()),
            (5, location_tuple()),
        ],
        vec![
            constant(0, Const::IntLiteral(five)),
            MirInstr::MaterializeLiteral {
                dest: Reg(1),
                value: Reg(0),
                target: int_storage(),
            },
            constant(2, Const::Int(1)),
            MirInstr::StoreToMem {
                dest: Reg(3),
                src: Reg(2),
            },
            MirInstr::IsRunInComptimeInterpreter { dest: Reg(4) },
            MirInstr::SourceLoc {
                dest: Reg(5),
                inline_count: Const::Value(CtValue::Index(1)),
                location: vec![site(10), site(40)],
            },
        ],
        1,
        Vec::new(),
    )
}

/// The first op of `T` in `program` imported, with `edit` applied to it.
fn edited<T: Op>(
    program: &MirProgram,
    edit: impl FnOnce(&mut Context, Ptr<Operation>),
) -> (Context, pliron::builtin::ops::ModuleOp) {
    let (mut ctx, module) = module(program);
    let op = first::<T>(&ctx, module.get_operation()).unwrap();
    edit(&mut ctx, op);
    (ctx, module)
}

fn form_gaps(program: &MirProgram) -> usize {
    let (ctx, module) = module(program);
    let mut count = 0;
    let mut stack = vec![module.get_operation()];
    while let Some(op) = stack.pop() {
        if Operation::is_op::<ParamConstantOp>(op, &ctx)
            && op
                .deref(&ctx)
                .attributes
                .0
                .contains_key(&ATTR_KEY_MOJITO_CONST_FORM)
        {
            count += 1;
        }
        for region in op.deref(&ctx).regions() {
            for block in pliron::linked_list::ContainsLinkedList::iter(&*region.deref(&ctx), &ctx) {
                stack.extend(pliron::linked_list::ContainsLinkedList::iter(
                    &*block.deref(&ctx),
                    &ctx,
                ));
            }
        }
    }
    count
}

#[test]
fn every_constant_form_round_trips() {
    crosses(&every_form());
    effects_cross(&the_rest());
}

/// The form gap rides on the three constants whose value alone reads as
/// another form: the function instance with a receiver and the one with no
/// arguments, and the parameter of a constant node.
#[test]
fn the_form_gap_rides_only_where_the_value_reads_otherwise() {
    assert_eq!(form_gaps(&every_form()), 3);
}

/// MIR's verifier admits no scalar `Const::Value` in a body, so the
/// `Value` form is checked on the attribute alone: each value a closed
/// form spells keeps its form.
#[test]
fn a_value_a_closed_form_spells_keeps_its_form() {
    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    let params = ParamContext::detached();
    for value in [
        CtValue::Int(9),
        CtValue::Bool(false),
        CtValue::Dtype(Dtype::Int8),
        CtValue::FuncSymbol(mojito_types::ct::FuncSymbolRef::bare("g")),
        CtValue::None,
    ] {
        let k = Const::Value(value);
        let ty = crate::types::import_type(&ctx, &Ty::int()).unwrap();
        let constant = super::import_constant(&ctx, &k, ty).unwrap();
        assert!(constant.form.is_some(), "{k:?}");
        let back =
            super::export_constant(&ctx, &ExportContext::from(params.clone()), &constant).unwrap();
        assert_eq!(format!("{back:?}"), format!("{k:?}"));
    }
}

#[test]
fn a_symbolic_parameter_constant_round_trips() {
    crosses(&symbolic());
}

/// Each list's value is typed at its `Array`, as upstream's attribute
/// is the `Array` value, and the gap keeps the list's meta-type.
#[test]
fn a_string_list_read_at_its_array_round_trips() {
    crosses(&name_lists());
    assert_eq!(form_gaps(&name_lists()), 2);
}

#[test]
fn the_other_constant_ops_round_trip() {
    crosses(&the_rest());
}

#[test]
fn a_module_of_constant_ops_prints_and_parses() {
    use pliron::irbuild::equivalence::{IGNORE_LOC_NAMES, operation_hash};
    use pliron::irfmt::parsers::spaced;
    use pliron::operation::verify_operation;
    use pliron::parsable::parse_from_str;
    use pliron::printable::Printable;

    for program in [every_form(), symbolic(), name_lists(), the_rest()] {
        let (ctx, module) = module(&program);
        verify_operation(module.get_operation(), &ctx).unwrap();
        let printed = module.get_operation().disp(&ctx).to_string();
        let mut other = Context::new();
        crate::register(&mut other).unwrap();
        let parsed =
            parse_from_str(spaced(Operation::top_level_parser()), &mut other, &printed).unwrap();
        verify_operation(parsed, &other).unwrap();
        assert_eq!(
            operation_hash(&other, parsed, &IGNORE_LOC_NAMES),
            operation_hash(&ctx, module.get_operation(), &IGNORE_LOC_NAMES)
        );
    }
}

/// P1.
#[test]
fn a_constant_without_a_value_is_refused() {
    let (ctx, module) = edited::<ParamConstantOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_VALUE.clone(), StringAttr::new("seven".into()));
    });
    invalid(
        &ctx,
        module,
        "requires a `kgen.param_expr` or `interp.uninitmem` value",
    );
}

/// P2: upstream's `verifyParamValueOp`.
#[test]
fn a_constant_typed_apart_from_its_value_is_refused() {
    let program = constants(
        &[(0, Ty::bool())],
        vec![constant(
            0,
            Const::Param(
                ParamContext::detached()
                    .constant(CtValue::Int(5))
                    .expect("a constant"),
            ),
        )],
        0,
        Vec::new(),
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "does not match result type");
}

/// P3.
#[test]
fn a_kgen_string_or_an_index_read_at_another_type_is_refused() {
    for k in [
        Const::Value(CtValue::KgenString("k".into())),
        Const::Value(CtValue::Index(1)),
    ] {
        let program = constants(&[(0, Ty::int())], vec![constant(0, k)], 0, Vec::new());
        let (ctx, module) = module(&program);
        invalid(&ctx, module, "`kgen.param_constant`'s value is read at");
    }
}

/// P4.
#[test]
fn a_name_list_gap_off_a_string_list_is_refused() {
    let (ctx, module) = edited::<ParamConstantOp>(&name_lists(), |ctx, op| {
        let int = crate::types::import_type(ctx, &Ty::int()).unwrap();
        op.deref_mut(ctx).attributes.set(
            ATTR_KEY_MOJITO_CONST_FORM.clone(),
            ConstFormAttr(PayloadConstForm::NameList(int)),
        );
    });
    invalid(&ctx, module, "not a compile-time string list at an `Array`");
}

/// C1.
#[test]
fn an_interpreter_test_not_typed_as_a_condition_is_refused() {
    let program = constants(
        &[(0, Ty::int())],
        vec![MirInstr::IsRunInComptimeInterpreter { dest: Reg(0) }],
        0,
        Vec::new(),
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "yields a `!kgen.scalar<bool>`");
}

/// L1.
#[test]
fn a_source_location_without_an_inline_count_is_refused() {
    let (ctx, module) = edited::<SourceLocOp>(&the_rest(), |ctx, op| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_INLINE_COUNT);
    });
    invalid(&ctx, module, "requires a `kgen.param_expr` `inlineCount`");
}

/// L2.
#[test]
fn a_source_location_counting_in_another_type_is_refused() {
    let mut program = the_rest();
    if let MirInstr::SourceLoc { inline_count, .. } = &mut *program.functions[0].1.body.instrs[5] {
        *inline_count = Const::Param(
            ParamContext::detached()
                .constant(CtValue::Bool(true))
                .expect("a constant"),
        );
    }
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`inlineCount` is an `index`");
}

/// L3.
#[test]
fn a_source_location_without_its_sites_is_refused() {
    let (ctx, module) = edited::<SourceLocOp>(&the_rest(), |ctx, op| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_SOURCE_SITES);
    });
    invalid(&ctx, module, "carries its `mojito_source_sites`");
}

/// L4.
#[test]
fn a_source_location_not_yielding_its_tuple_is_refused() {
    let mut program = the_rest();
    program.functions[0].1.reg_types.insert(5, Ty::int());
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "yields a `Tuple[index, index, !kgen.string]`");
}

/// The elaborator names the tuple by its instance, which a source location
/// yields too.
#[test]
fn a_source_location_yields_an_instance_of_its_tuple() {
    let instance = |symbol| nominal_type(symbol, vec![index(), index(), kgen_string()]);
    let mut program = the_rest();
    let registers = &mut program.functions[0].1.reg_types;
    registers.insert(5, instance("Tuple$mono$Tindex$Tindex$Tstring"));
    crosses(&program);
    let registers = &mut program.functions[0].1.reg_types;
    registers.insert(5, instance("Triple$mono$Tindex$Tindex$Tstring"));
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "yields a `Tuple[index, index, !kgen.string]`");
}

/// S1.
#[test]
fn a_store_to_memory_not_yielding_a_reference_is_refused() {
    let mut program = the_rest();
    program.functions[0].1.reg_types.insert(3, Ty::int());
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`mojito.store_to_mem` yields a `!lit.ref`");
}

/// S2.
#[test]
fn a_store_to_memory_of_another_referent_is_refused() {
    let mut program = the_rest();
    program.functions[0].1.reg_types.insert(2, Ty::bool());
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "yields a reference to");
}

/// M1.
#[test]
fn a_literal_materialized_outside_a_simd_storage_is_refused() {
    let mut program = the_rest();
    let function = &mut program.functions[0].1;
    function.reg_types.insert(1, Ty::int());
    if let MirInstr::MaterializeLiteral { target, .. } = &mut *function.body.instrs[1] {
        *target = Ty::int();
    }
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "targets a `!kgen.simd` storage");
}

/// M2.
#[test]
fn a_materialization_of_no_literal_is_refused() {
    let mut program = the_rest();
    program.functions[0].1.reg_types.insert(0, Ty::int());
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "converts an `IntLiteral` or a `FloatLiteral`");
}

/// Upstream's converted attribute is the result's type, so a target
/// other than the register's would not come back (R1958).
#[test]
fn a_literal_materialized_into_a_register_of_another_type_is_refused_on_import() {
    let mut program = the_rest();
    program.functions[0]
        .1
        .reg_types
        .insert(1, kgen_simd_ty(Dtype::Float64, 1));
    refused(&program, "typed otherwise (R1958)");
}

#[test]
fn every_constant_op_is_registered() {
    for name in [
        ParamConstantOp::get_opid_static(),
        IsRunInComptimeInterpreterOp::get_opid_static(),
        SourceLocOp::get_opid_static(),
        StoreToMemOp::get_opid_static(),
        LiteralMaterializeOp::get_opid_static(),
    ] {
        let name = name.to_string();
        assert!(
            crate::inventory::DIALECT_OPS
                .iter()
                .any(|op| op.name == name),
            "{name}"
        );
    }
}
