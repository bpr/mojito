//! The aggregate ops: a hand-built MIR body MIR's verifier accepts
//! round-trips with every aggregate form, each op declares its effects,
//! and each malformed op is refused with its diagnostic.

use std::collections::HashMap;

use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::{Operation, verify_operation};
use pliron::opts::dce::SideEffects;
use pliron::r#type::Typed;

use mojito_checked::declaration::StructDeclaration;
use mojito_mir::mir::core::Effects;
use mojito_mir::mir::{Const, MirInstr, MirProgram, MirTerm, Reg};
use mojito_types::ct::CtValue;
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{AddressSpaceSlot, Ty, TyArg, TyKind};

use super::{StructConcatOp, StructCreateOp, StructExtractOp, StructLoadIndirectOp};
use crate::effects::MemoryEffectsInterface;
use crate::kgen::call::tests::{
    body, crosses, declaration, first, func_ty, invalid, module, program, purity_crosses,
};
use crate::kgen::call::{ATTR_KEY_CALLEE, FuncSymbolAttr, verify_symbol_uses};
use crate::kgen::constant::{bool_scalar, import_constant};
use crate::kgen::memory::ATTR_KEY_INDEX;
use crate::mojito::aggregate::{ATTR_KEY_FIELD, ClosureMakeOp, FieldGetOp};
use crate::types::import_type;

fn address(element: Ty) -> Ty {
    Ty::kgen_pointer(element, AddressSpaceSlot::Known(0))
}

fn reference(referent: Ty) -> Ty {
    Ty::lit_ref(RefTy {
        referent,
        origin: Origin::Untracked { mutable: false },
        mutability: Mutability::Immutable,
        address_space: AddressSpaceSlot::Known(0),
    })
}

fn literal(elements: Vec<Ty>) -> Ty {
    Ty::new(TyKind::Tuple(elements))
}

fn pair() -> Ty {
    literal(vec![Ty::int(), Ty::bool()])
}

fn nominal() -> Ty {
    Ty::new(TyKind::Struct(SymbolRef::new("S"), Vec::new()))
}

fn closure() -> Ty {
    Ty::new(TyKind::Func(Box::new(func_ty(Vec::new(), Ty::int()))))
}

fn create(dest: u32, fields: &[u32]) -> MirInstr {
    MirInstr::MakeStruct {
        dest: Reg(dest),
        fields: fields.iter().map(|field| Reg(*field)).collect(),
    }
}

fn extract(dest: u32, base: u32, index: Const) -> MirInstr {
    MirInstr::StructExtract {
        dest: Reg(dest),
        base: Reg(base),
        index,
    }
}

fn concat(dest: u32, structs: &[u32]) -> MirInstr {
    MirInstr::StructConcat {
        dest: Reg(dest),
        structs: structs.iter().map(|reg| Reg(*reg)).collect(),
    }
}

fn load_indirect(dest: u32, pack: u32) -> MirInstr {
    MirInstr::LoadIndirect {
        dest: Reg(dest),
        pack: Reg(pack),
    }
}

fn field(dest: u32, base: u32) -> MirInstr {
    MirInstr::GetField {
        dest: Reg(dest),
        base: Reg(base),
        field: "x".to_string(),
    }
}

fn make_closure(dest: u32, captured: &[u32]) -> MirInstr {
    MirInstr::MakeClosure {
        dest: Reg(dest),
        function: SymbolRef::new("g"),
        captures: Vec::new(),
        captured: captured.iter().map(|reg| Reg(*reg)).collect(),
        arguments: Vec::new(),
    }
}

/// `f(%r0: Int, %r1: Bool, %r2: ref Int, %r3: !kgen.pointer Int, %r4: S)
/// -> Int` over `defined`, holding `instrs`, returning `%r0`, beside the
/// lifted `g(!kgen.pointer Int) -> Int` a closure names.
fn aggregates(defined: &[(u32, Ty)], instrs: Vec<MirInstr>) -> MirProgram {
    program(
        body(
            &[
                (0, Ty::int()),
                (1, Ty::bool()),
                (2, reference(Ty::int())),
                (3, address(Ty::int())),
                (4, nominal()),
            ],
            defined,
            instrs,
            MirTerm::Return(Some(Reg(0))),
        ),
        vec![declaration("g", &[address(Ty::int())], Ty::int())],
    )
}

/// Every aggregate form: a pair built and read at each index form,
/// concatenated, a struct of pointers loaded through, fields read of a
/// value and through a reference, and a closure over an address.
fn every_form() -> MirProgram {
    aggregates(
        &[
            (5, pair()),
            (6, Ty::int()),
            (7, Ty::bool()),
            (
                8,
                literal(vec![Ty::int(), Ty::bool(), Ty::int(), Ty::bool()]),
            ),
            (9, literal(vec![address(Ty::int())])),
            (10, literal(vec![Ty::int()])),
            (11, Ty::int()),
            (12, Ty::int()),
            (13, closure()),
            (14, Ty::int()),
        ],
        vec![
            create(5, &[0, 1]),
            extract(6, 5, Const::Int(0)),
            extract(7, 5, Const::Value(CtValue::Index(1))),
            concat(8, &[5, 5]),
            create(9, &[3]),
            load_indirect(10, 9),
            field(11, 4),
            field(12, 2),
            make_closure(13, &[3]),
            extract(14, 10, Const::Value(CtValue::Int(0))),
        ],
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

#[test]
fn every_aggregate_form_round_trips() {
    crosses(&every_form());
    purity_crosses(&every_form());
}

/// Each op declares its core row's effects where it has one, and none is
/// kept when nothing reads it; a field read through a reference reads.
#[test]
fn each_op_declares_its_effects() {
    let (ctx, module) = module(&every_form());
    let root = module.get_operation();
    let declared = |op: Option<Ptr<Operation>>| {
        let op = Operation::get_op_dyn(op.unwrap(), &ctx);
        pliron::op::op_cast::<dyn MemoryEffectsInterface>(op.as_ref())
            .expect("an op with a core row")
            .effects()
    };
    assert_eq!(declared(first::<StructCreateOp>(&ctx, root)), Effects::PURE);
    assert_eq!(
        declared(first::<StructExtractOp>(&ctx, root)),
        Effects::PURE
    );
    assert_eq!(declared(first::<ClosureMakeOp>(&ctx, root)), Effects::READS);
    let fields: Vec<_> = {
        let mut fields = Vec::new();
        let mut stack = vec![root];
        while let Some(op) = stack.pop() {
            if let Some(field) = Operation::get_op::<FieldGetOp>(op, &ctx) {
                fields.push(field);
            }
            for region in op.deref(&ctx).regions() {
                for block in region.deref(&ctx).iter(&ctx) {
                    stack.extend(block.deref(&ctx).iter(&ctx));
                }
            }
        }
        fields
    };
    let mut effects: Vec<_> = fields.iter().map(|field| field.effects(&ctx)).collect();
    effects.sort_by_key(|effects| effects.contains(Effects::READS));
    assert_eq!(effects, [Effects::PURE, Effects::READS]);
    for op in [
        first::<StructCreateOp>(&ctx, root),
        first::<StructExtractOp>(&ctx, root),
        first::<StructConcatOp>(&ctx, root),
        first::<StructLoadIndirectOp>(&ctx, root),
        first::<FieldGetOp>(&ctx, root),
        first::<ClosureMakeOp>(&ctx, root),
    ] {
        let op = Operation::get_op_dyn(op.unwrap(), &ctx);
        let side = pliron::op::op_cast::<dyn SideEffects>(op.as_ref())
            .expect("a dead-code answer")
            .has_side_effects(&ctx);
        assert!(!side);
    }
}

/// SC1.
#[test]
fn a_create_of_no_struct_is_refused() {
    let program = aggregates(&[(5, Ty::index())], vec![create(5, &[0])]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`kgen.struct_create` yields a `!kgen.struct`, a `!lit.ref_pack`, or a `!lit.struct`",
    );
}

/// SC2: upstream's `TypesMatchWith` over the element list.
#[test]
fn a_create_of_too_few_operands_is_refused() {
    let program = aggregates(&[(5, pair())], vec![create(5, &[0])]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "passes 1 operands for 2 elements");
}

/// SC3.
#[test]
fn a_create_of_another_type_is_refused() {
    let program = aggregates(&[(5, pair())], vec![create(5, &[1, 0])]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`kgen.struct_create`'s operand 0 is a");
}

/// `S`'s declaration: `x: Int, y: Bool`.
fn structure() -> StructDeclaration {
    StructDeclaration {
        name: "S".to_string(),
        module: "probe".to_string(),
        fields: vec![("x".to_string(), Ty::int()), ("y".to_string(), Ty::bool())],
        param_decls: Vec::new(),
        explicit_destructors: HashMap::new(),
        provided_defaults: Vec::new(),
        explicit_destroy: None,
        conformances: Vec::new(),
        declared: Vec::new(),
        register_passable: false,
        transparent_wrapper: false,
        associated_types: Vec::new(),
        parameterized_associated_types: Vec::new(),
        associated_values: Vec::new(),
        parameterized_associated_values: Vec::new(),
        members: Vec::new(),
        witness_tables: Vec::new(),
    }
}

/// [`aggregates`] creating `%r5` of type `result` from `fields`, beside
/// `S`'s declaration.
fn nominal_creation(result: Ty, fields: &[u32]) -> MirProgram {
    let mut program = aggregates(&[(5, result)], vec![create(5, fields)]);
    program.declarations.structs = vec![structure()];
    program
}

/// `S` applied to `Int`, read at its template's fields.
fn applied() -> Ty {
    Ty::new(TyKind::Struct(
        SymbolRef::new("S"),
        vec![TyArg::Ty(Ty::int())],
    ))
}

/// The verifier's verdict on `program` imported: its ops, then the
/// module's symbol uses.
fn verified(program: &MirProgram) -> pliron::result::Result<()> {
    let (ctx, module) = module(program);
    verify_operation(module.get_operation(), &ctx)
        .and_then(|()| verify_symbol_uses(&ctx, module, &|_| None))
}

#[test]
fn a_nominal_create_round_trips() {
    crosses(&nominal_creation(nominal(), &[0, 1]));
}

/// SC4: MIR's `verify_struct_creation`, one operand per declared field.
#[test]
fn a_nominal_create_of_too_few_operands_is_refused() {
    let (ctx, module) = module(&nominal_creation(nominal(), &[0]));
    invalid(&ctx, module, "passes 1 operands for the 2 fields of `S`");
}

/// SC5: a concrete instance's operands are its fields' types.
#[test]
fn a_nominal_create_of_another_type_is_refused() {
    let (ctx, module) = module(&nominal_creation(nominal(), &[1, 0]));
    invalid(&ctx, module, "`kgen.struct_create`'s operand 0 is a");
}

/// SC6: an application's fields are the instance's to type, so only its
/// count is checked.
#[test]
fn a_template_create_checks_its_count_alone() {
    assert!(verified(&nominal_creation(applied(), &[1, 0])).is_ok());
    let (ctx, module) = module(&nominal_creation(applied(), &[1]));
    invalid(&ctx, module, "passes 1 operands for the 2 fields of");
}

/// SC7: MLIR's symbol-use verification.
#[test]
fn a_create_of_an_undeclared_struct_is_refused() {
    let mut program = nominal_creation(nominal(), &[0, 1]);
    program.declarations.structs.clear();
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`kgen.struct_create` builds `S`, which neither the module nor a package it links declares",
    );
}

/// SE1.
#[test]
fn an_extract_of_no_literal_struct_is_refused() {
    let program = aggregates(&[(5, Ty::int())], vec![extract(5, 0, Const::Int(0))]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "expects a `!kgen.struct` or a `!lit.ref_pack` operand",
    );
}

/// SE2.
#[test]
fn an_extract_without_its_index_is_refused() {
    let (ctx, module) = edited::<StructExtractOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_INDEX);
    });
    invalid(&ctx, module, "carries a `kgen.param_expr` `index`");
}

/// SE3: upstream's `AttrOfType<Index>`.
#[test]
fn an_extract_at_a_bool_is_refused() {
    let (ctx, module) = edited::<StructExtractOp>(&every_form(), |ctx, op| {
        let ty = bool_scalar(ctx);
        let index = import_constant(ctx, &Const::Bool(true), ty).unwrap();
        let crate::kgen::constant::ConstantAttr::Param(index) = index.value else {
            unreachable!("a closed constant is a parameter attribute");
        };
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_INDEX.clone(), index);
    });
    invalid(
        &ctx,
        module,
        "`kgen.struct_extract`'s `index` is an `index`",
    );
}

/// SE4.
#[test]
fn an_extract_out_of_bounds_is_refused() {
    let program = aggregates(
        &[(5, pair()), (6, Ty::int())],
        vec![create(5, &[0, 1]), extract(6, 5, Const::Int(2))],
    );
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "index 2 is out of bounds for struct with 2 elements",
    );
}

/// SE5.
#[test]
fn an_extract_of_another_type_is_refused() {
    let program = aggregates(
        &[(5, pair()), (6, Ty::int())],
        vec![create(5, &[0, 1]), extract(6, 5, Const::Int(1))],
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "is not element 1 of");
}

/// CC1.
#[test]
fn a_concat_of_nothing_is_refused() {
    let (mut ctx, module) = module(&every_form());
    let op = first::<StructConcatOp>(&ctx, module.get_operation()).unwrap();
    let result = op.deref(&ctx).get_result(0).get_type(&ctx);
    StructConcatOp::new(&mut ctx, Vec::new(), result)
        .get_operation()
        .insert_after(&ctx, op);
    invalid(&ctx, module, "concatenates one or more structs");
}

/// CC2.
#[test]
fn a_concat_of_no_literal_struct_is_refused() {
    let program = aggregates(&[(5, pair())], vec![concat(5, &[0])]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`kgen.struct_concat`'s operand 0 is a");
}

/// CC3.
#[test]
fn a_concat_into_another_struct_is_refused() {
    let program = aggregates(
        &[(5, pair()), (6, pair())],
        vec![create(5, &[0, 1]), concat(6, &[5, 5])],
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "is not its operands' elements in order");
}

/// CC4.
#[test]
fn a_concat_into_no_literal_struct_is_refused() {
    let program = aggregates(
        &[(5, pair()), (6, Ty::int())],
        vec![create(5, &[0, 1]), concat(6, &[5])],
    );
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`kgen.struct_concat` yields a `!kgen.struct` or a `!lit.ref_pack`",
    );
}

/// LI1.
#[test]
fn a_load_indirect_of_no_struct_is_refused() {
    let program = aggregates(&[(5, pair())], vec![load_indirect(5, 0)]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "loads a `!kgen.struct` into a `!kgen.struct`");
}

/// LI2.
#[test]
fn a_load_indirect_of_no_pointers_is_refused() {
    let program = aggregates(
        &[(5, pair()), (6, pair())],
        vec![create(5, &[0, 1]), load_indirect(6, 5)],
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "is not a `!kgen.struct` of `!kgen.pointer`s");
}

/// LI3: upstream's `inferReturnTypes`.
#[test]
fn a_load_indirect_of_another_type_is_refused() {
    let program = aggregates(
        &[
            (5, literal(vec![address(Ty::int())])),
            (6, literal(vec![Ty::bool()])),
        ],
        vec![create(5, &[3]), load_indirect(6, 5)],
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "is not the struct of its operand's pointees");
}

/// FG1.
#[test]
fn a_field_read_without_its_name_is_refused() {
    let (ctx, module) = edited::<FieldGetOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_FIELD);
    });
    invalid(&ctx, module, "`mojito.field_get` carries its `field`");
}

/// FG2.
#[test]
fn a_field_read_of_no_struct_is_refused() {
    let program = aggregates(&[(5, Ty::int())], vec![field(5, 3)]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "reads a field of a struct, not of");
}

/// CM1.
#[test]
fn a_closure_without_its_callee_is_refused() {
    let (ctx, module) = edited::<ClosureMakeOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_CALLEE);
    });
    invalid(&ctx, module, "`mojito.closure_make` carries its `callee`");
}

/// CM2.
#[test]
fn a_closure_yielding_no_callable_is_refused() {
    let program = aggregates(&[(5, Ty::int())], vec![make_closure(5, &[3])]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "yields a `!kgen.func` or a `!kgen.generator`");
}

/// CM3.
#[test]
fn a_closure_capturing_a_value_is_refused() {
    let program = aggregates(&[(5, closure())], vec![make_closure(5, &[0])]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "capture 0 is a");
}

/// CM4: MLIR's symbol-use verification.
#[test]
fn a_closure_of_an_unknown_function_is_refused() {
    let (ctx, module) = edited::<ClosureMakeOp>(&every_form(), |ctx, op| {
        let signature = import_type(ctx, &closure()).unwrap();
        let callee = FuncSymbolAttr {
            symbol: "h".to_string(),
            arguments: Vec::new(),
            signature,
        };
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_CALLEE.clone(), callee);
    });
    invalid(
        &ctx,
        module,
        "`mojito.closure_make` names `h`, which neither the module nor a package it links defines",
    );
}

/// A closure still holding its captured places, `lower-memory`'s input,
/// is refused on import.
#[test]
fn a_closure_over_places_is_refused_on_import() {
    let mut program = every_form();
    let function = &mut program.functions[0].1;
    for instruction in &mut function.body.instrs {
        if let MirInstr::MakeClosure { captures, .. } = &mut **instruction {
            captures.push(mojito_mir::mir::MirClosureCapture {
                place: mojito_mir::mir::MirPlace::root(0, Some(Ty::int())),
            });
        }
    }
    crate::kgen::call::tests::refused(&program, "captures places, `lower-memory`'s input");
}
