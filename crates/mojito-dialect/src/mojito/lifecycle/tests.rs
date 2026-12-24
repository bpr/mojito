//! The lifecycle ops: a hand-built MIR body MIR's verifier accepts
//! round-trips with every copy, move, and drop form, each op declares its
//! effects, and each malformed op, a named one among them, is refused with
//! its diagnostic.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;

use mojito_checked::checked::StructConformance;
use mojito_ir::effects::Effects;
use mojito_ir::{Reg, UseMode};
use mojito_mir::mir::{MirInstr, MirProgram, MirTerm};
use mojito_types::origin::{Mutability, Origin};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{GenericConstraint, Ty, TyKind, ref_pack_pointers};

use super::{
    ATTR_KEY_MOJITO_ELEMENT, DestroyOp, DropRegOp, PointerDestroyOp, PointerTakeOp, ValueCopyOp,
    ValueMoveOp, set_destructor,
};
use crate::kgen::call::FuncSymbolAttr;
use crate::kgen::call::tests::{
    body, crosses, declaration, effects_cross, first, invalid, module, program, unplaced,
};
use crate::lit::ownership::tests::{edited_ownership, every_ownership_form, pointer};
use crate::lit::var::tests::{declaring_members, int, slotted, use_var};
use crate::mojito::slot::ATTR_KEY_MOJITO_PLACE;
use crate::mojito::variant::set_constructor;
use crate::round_trip::round_trip_parametric;
use crate::types::{PayloadTyArg, import_type};

fn nominal() -> Ty {
    Ty::new(TyKind::Struct(SymbolRef::new("S"), Vec::new()))
}

fn pack() -> Ty {
    Ty::new(TyKind::LitRefPack {
        elements: vec![Ty::int()],
        origin: Origin::Untracked { mutable: false },
        mutability: Mutability::Immutable,
    })
}

fn named(symbol: Option<&str>) -> Option<SymbolRef> {
    symbol.map(SymbolRef::new)
}

fn copy(dest: u32, value: u32, constructor: Option<&str>) -> MirInstr {
    MirInstr::CopyValue {
        dest: Reg(dest),
        value: Reg(value),
        constructor: named(constructor),
    }
}

fn moved(dest: u32, value: u32, constructor: Option<&str>) -> MirInstr {
    MirInstr::MoveValue {
        dest: Reg(dest),
        value: Reg(value),
        constructor: named(constructor),
    }
}

fn drop(reg: u32, destructor: Option<&str>) -> MirInstr {
    MirInstr::Drop {
        reg: Reg(reg),
        destructor: named(destructor),
    }
}

/// `f(%r0: Int, %r1: S, %r2: !lit.ref_pack<Int>) -> Int` over `defined`,
/// holding `instrs`, returning `%r0`, beside a destructor a malformed
/// drop may name.
fn lifecycle(defined: &[(u32, Ty)], instrs: Vec<MirInstr>) -> MirProgram {
    program(
        body(
            &[(0, Ty::int()), (1, nominal()), (2, pack())],
            defined,
            instrs,
            MirTerm::Return(Some(Reg(0))),
        ),
        vec![declaration("I.__deinit__", &[Ty::int()], Ty::none())],
    )
}

/// Every lifecycle form: copies of a value and of a reference pack at its
/// pointers, moves, and drops of a register-passable value and of a
/// struct, none naming a member, as drop elaboration leaves them.
fn every_form() -> MirProgram {
    let pointers = ref_pack_pointers(&pack()).unwrap();
    lifecycle(
        &[
            (3, Ty::int()),
            (4, nominal()),
            (5, pointers),
            (6, Ty::int()),
            (7, nominal()),
            (8, nominal()),
            (9, Ty::int()),
        ],
        vec![
            copy(3, 0, None),
            copy(4, 1, None),
            copy(5, 2, None),
            moved(6, 3, None),
            moved(7, 4, None),
            moved(8, 7, None),
            copy(9, 0, None),
            drop(9, None),
            drop(6, None),
        ],
    )
}

/// Each lifecycle op's name, and `program` imported with `edit` applied
/// to the first op of that kind.
fn edited_each(
    program: &MirProgram,
    edit: impl Fn(&mut Context, Ptr<Operation>),
) -> Vec<(&'static str, Context, pliron::builtin::ops::ModuleOp)> {
    type Find = fn(&Context, Ptr<Operation>) -> Option<Ptr<Operation>>;
    let finds: [(&str, Find); 3] = [
        ("mojito.value_copy", first::<ValueCopyOp>),
        ("mojito.value_move", first::<ValueMoveOp>),
        ("mojito.drop_reg", first::<DropRegOp>),
    ];
    finds
        .into_iter()
        .map(|(name, find)| {
            let (mut ctx, module) = module(program);
            let op = find(&ctx, module.get_operation()).unwrap();
            edit(&mut ctx, op);
            (name, ctx, module)
        })
        .collect()
}

/// A `kgen.func_symbol` naming `symbol`, typed as some signature, with
/// `arguments`.
fn member(ctx: &Context, symbol: &str, arguments: Vec<PayloadTyArg>) -> FuncSymbolAttr {
    FuncSymbolAttr {
        symbol: symbol.to_string(),
        arguments,
        signature: import_type(ctx, &Ty::int()).unwrap(),
    }
}

#[test]
fn every_lifecycle_form_round_trips() {
    crosses(&every_form());
    effects_cross(&every_form());
}

/// A copy reads, by `value.copy`'s core row, so one unread is dead; a
/// move and a drop have no row, so they may do anything.
#[test]
fn each_op_declares_its_effects() {
    let (ctx, imported) = module(&every_form());
    let root = imported.get_operation();
    let copies =
        Operation::get_op::<ValueCopyOp>(first::<ValueCopyOp>(&ctx, root).unwrap(), &ctx).unwrap();
    assert_eq!(copies.effects(&ctx), Effects::READS);
    assert!(!copies.has_side_effects(&ctx));
    let moves =
        Operation::get_op::<ValueMoveOp>(first::<ValueMoveOp>(&ctx, root).unwrap(), &ctx).unwrap();
    assert_eq!(moves.effects(&ctx), Effects::ANY);
    assert!(moves.has_side_effects(&ctx));
    let drops =
        Operation::get_op::<DropRegOp>(first::<DropRegOp>(&ctx, root).unwrap(), &ctx).unwrap();
    assert_eq!(drops.effects(&ctx), Effects::ANY);
    assert!(drops.has_side_effects(&ctx));
}

/// VC1, VM1, DR1: an op naming a member in a lowered body, which drop
/// elaboration calls.
#[test]
fn a_named_lifecycle_op_in_a_lowered_body_is_refused() {
    let edits = edited_each(&every_form(), |ctx, op| {
        let named = Some(member(ctx, "I.__deinit__", Vec::new()));
        if Operation::is_op::<DropRegOp>(op, ctx) {
            set_destructor(ctx, op, named);
        } else {
            set_constructor(ctx, op, named);
        }
    });
    for (name, ctx, module) in edits {
        invalid(
            &ctx,
            module,
            &format!(
                "`{name}` in a lowered body names `I.__deinit__`, which drop elaboration calls"
            ),
        );
    }
}

/// A copy, a move, and a death naming their members, as a body keeping
/// its slots holds them before drop elaboration, each the one its struct
/// records.
#[test]
fn named_lifecycle_sites_in_a_slot_body_round_trip() {
    let program = slotted(
        1,
        &[("p", nominal())],
        &[
            (0, Ty::int()),
            (1, nominal()),
            (2, nominal()),
            (3, nominal()),
        ],
        vec![
            use_var(1, 0, UseMode::BorrowShared),
            copy(2, 1, Some("S.__copyinit__")),
            moved(3, 2, Some("S.__moveinit__")),
            drop(3, Some("S.__deinit__")),
            int(0, 1),
        ],
    );
    let members = ["__copyinit__", "__moveinit__", "__deinit__"];
    let mut program = declaring_members(program, &members);
    program.declarations.structs[0]
        .declared
        .push(StructConformance {
            trait_name: "RegisterPassable".to_string(),
            conditions: vec![GenericConstraint::Bool(true)],
        });
    round_trip_parametric(&program, &unplaced, &|_| None).unwrap_or_else(|error| panic!("{error}"));
}

/// A slot's death and a destroy through a pointer, each naming the
/// destructor its struct records, as drop elaboration names them.
#[test]
fn named_deaths_round_trip() {
    let mut program = declaring_members(every_ownership_form(), &["__deinit__"]);
    let named = || Some(SymbolRef::new("S.__deinit__"));
    for instruction in &mut program.functions[0].1.body.instrs {
        match &mut **instruction {
            MirInstr::PointerStorageDestroy { destructor, .. } => *destructor = named(),
            ended @ MirInstr::MarkDestroyed { .. } => {
                *ended = MirInstr::DropVar {
                    var: 2,
                    destructor: named(),
                };
            }
            _ => {}
        }
    }
    round_trip_parametric(&program, &unplaced, &|_| None).unwrap_or_else(|error| panic!("{error}"));
}

/// DS1 and DS2: a death of a value that is no place's reference, and one
/// carrying no place of a step, which ends no slot.
#[test]
fn a_malformed_destroy_is_refused() {
    let (ctx, module) = edited_ownership::<DestroyOp>(|ctx, op, constant| {
        Operation::replace_operand(op, ctx, 0, constant);
    });
    invalid(
        &ctx,
        module,
        "`mojito.destroy` marks a place's reference, a slot or its step",
    );
    let (ctx, module) = edited_ownership::<DestroyOp>(|ctx, op, _| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_PLACE);
    });
    invalid(
        &ctx,
        module,
        "`mojito.destroy` carrying no `mojito.place` ends a slot",
    );
}

/// PT1, PT2, PD1, and PD2: a pointer load carrying no element, and one in
/// a lowered body, which `lower-lit` leaves none of.
#[test]
fn a_malformed_pointer_load_is_refused() {
    let unelemented = |ctx: &Context, op: Ptr<Operation>, _| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_ELEMENT);
    };
    let (ctx, edited) = edited_ownership::<PointerTakeOp>(unelemented);
    invalid(
        &ctx,
        edited,
        "`mojito.pointer_take` carries its `mojito_element`",
    );
    let (ctx, edited) = edited_ownership::<PointerDestroyOp>(unelemented);
    invalid(
        &ctx,
        edited,
        "`mojito.pointer_destroy` carries its `mojito_element`",
    );
    let take = MirInstr::PointerStorageTake {
        dest: Reg(2),
        pointer: Reg(0),
        index: Reg(1),
        element: nominal(),
    };
    let destroy = MirInstr::PointerStorageDestroy {
        dest: Reg(2),
        pointer: Reg(0),
        index: Reg(1),
        element: nominal(),
        destructor: None,
    };
    for (name, instruction, result) in [
        ("mojito.pointer_take", take, nominal()),
        ("mojito.pointer_destroy", destroy, Ty::none()),
    ] {
        let lowered = program(
            body(
                &[(0, pointer()), (1, Ty::int())],
                &[(2, result)],
                vec![instruction],
                MirTerm::Return(Some(Reg(1))),
            ),
            Vec::new(),
        );
        let (ctx, imported) = module(&lowered);
        invalid(
            &ctx,
            imported,
            &format!("`{name}` in a lowered body, which `lower-lit` lowers"),
        );
    }
}

/// VC2.
#[test]
fn a_copy_at_another_type_is_refused() {
    let program = lifecycle(&[(3, Ty::bool())], vec![copy(3, 0, None)]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`mojito.value_copy` copies a");
}

/// VM2.
#[test]
fn a_move_at_another_type_is_refused() {
    let program = lifecycle(&[(3, Ty::bool())], vec![moved(3, 0, None)]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`mojito.value_move` moves a");
}

/// A site naming its member is refused on import, as MIR's verifier
/// refuses it in a lowered body.
#[test]
fn a_named_site_is_refused_on_import() {
    let program = lifecycle(&[], vec![drop(0, Some("I.__deinit__"))]);
    crate::kgen::call::tests::refused(
        &program,
        "a lifecycle site of `f` names `I.__deinit__`, which drop elaboration calls",
    );
}
