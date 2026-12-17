//! The lifecycle ops: a hand-built MIR body MIR's verifier accepts
//! round-trips with every copy, move, and drop form, each op declares its
//! effects, and each malformed op, a named one among them, is refused with
//! its diagnostic.

use pliron::builtin::attributes::StringAttr;
use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;

use mojito_mir::mir::core::Effects;
use mojito_mir::mir::{MirInstr, MirProgram, MirTerm, Reg};
use mojito_types::origin::{Mutability, Origin};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyKind, ref_pack_pointers};

use super::{DropRegOp, ValueCopyOp, ValueMoveOp};
use crate::kgen::call::tests::{
    body, crosses, declaration, effects_cross, first, invalid, module, program,
};
use crate::kgen::call::{ATTR_KEY_CALLEE, FuncSymbolAttr};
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

/// VC1, VM1, DR1: an op naming a member, which drop elaboration calls.
#[test]
fn a_named_lifecycle_op_is_refused() {
    let edits = edited_each(&every_form(), |ctx, op| {
        let member = member(ctx, "I.__deinit__", Vec::new());
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_CALLEE.clone(), member);
    });
    for (name, ctx, module) in edits {
        invalid(
            &ctx,
            module,
            &format!("`{name}` names a member, which drop elaboration calls"),
        );
    }
    let edits = edited_each(&every_form(), |ctx, op| {
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_CALLEE.clone(), StringAttr::new("S".to_string()));
    });
    for (name, ctx, module) in edits {
        invalid(
            &ctx,
            module,
            &format!("`{name}` names a member, which drop elaboration calls"),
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
