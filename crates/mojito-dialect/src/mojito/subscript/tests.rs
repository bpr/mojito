//! The storage-destroy op: hand-built MIR bodies MIR's verifier accepts
//! round-trip with every storage-destroy form, the op may do anything, and
//! each malformed op is refused with its diagnostic. A subscript naming
//! an accessor, which MIR lowering names as the call of its accessor, is
//! refused on import.

use pliron::builtin::attributes::TypeAttr;
use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;

use mojito_mir::mir::{MirInstr, MirProgram, MirSubscriptArg, MirTerm, Reg};
use mojito_types::origin::{Mutability, Origin};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{AddressSpaceSlot, Ty};

use super::{ATTR_KEY_ELEMENT, PointerDestroyOp};
use crate::kgen::call::tests::{
    body, crosses, declaration, first, invalid, module, program, refused,
};
use crate::kgen::call::{ATTR_KEY_CALLEE, FuncSymbolAttr};
use crate::types::{PayloadTyArg, import_type};

fn space() -> AddressSpaceSlot {
    AddressSpaceSlot::Known(0)
}

fn pointer(mutability: &Mutability) -> Ty {
    Ty::pointer(
        Ty::int(),
        Origin::Untracked {
            mutable: *mutability == Mutability::Mutable,
        },
        mutability,
        space(),
    )
}

fn destroy(dest: u32, destructor: Option<&str>) -> MirInstr {
    MirInstr::PointerStorageDestroy {
        dest: Reg(dest),
        pointer: Reg(3),
        index: Reg(1),
        element: Ty::int(),
        destructor: destructor.map(SymbolRef::new),
    }
}

/// `f(%r0: Int, %r1: Int, %r2: Int, %r3: Pointer[Int, mut]) -> Int` over
/// `defined`, holding `instrs`, returning `%r1`, beside the destructor
/// its ops name.
fn storage(defined: &[(u32, Ty)], instrs: Vec<MirInstr>) -> MirProgram {
    program(
        body(
            &[
                (0, Ty::int()),
                (1, Ty::int()),
                (2, Ty::int()),
                (3, pointer(&Mutability::Mutable)),
            ],
            defined,
            instrs,
            MirTerm::Return(Some(Reg(1))),
        ),
        vec![declaration("I.__deinit__", &[Ty::int()], Ty::none())],
    )
}

/// Two destroys naming no destructor, as drop elaboration leaves them (it
/// calls a destroy's named destructor).
fn destroys() -> MirProgram {
    storage(
        &[(8, Ty::none()), (9, Ty::none())],
        vec![destroy(8, None), destroy(9, None)],
    )
}

/// `program` imported with `edit` applied to its first `T` op.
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
fn every_destroy_form_round_trips() {
    crosses(&destroys());
}

/// A storage destroy has no core row, so it may do anything and is kept.
#[test]
fn a_destroy_has_side_effects() {
    let (ctx, module) = module(&destroys());
    let destroy = first::<PointerDestroyOp>(&ctx, module.get_operation()).unwrap();
    assert!(
        Operation::get_op::<PointerDestroyOp>(destroy, &ctx)
            .unwrap()
            .has_side_effects(&ctx)
    );
}

/// PD1: a destroy without its element type.
#[test]
fn a_destroy_without_its_element_is_refused() {
    let (ctx, module) = edited::<PointerDestroyOp>(&destroys(), |ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_ELEMENT);
    });
    invalid(
        &ctx,
        module,
        "`mojito.pointer_destroy` carries its `element` type",
    );
}

/// PD2: a destroy of another element, and one through an immutable
/// pointer.
#[test]
fn a_destroy_through_other_storage_is_refused() {
    let (ctx, other) = edited::<PointerDestroyOp>(&destroys(), |ctx, op| {
        let bool = import_type(ctx, &Ty::bool()).unwrap();
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_ELEMENT.clone(), TypeAttr::new(bool));
    });
    invalid(
        &ctx,
        other,
        "through a mutable `Pointer` or `!lit.ref` of it",
    );
    let mut program = destroys();
    program.functions[0]
        .1
        .reg_types
        .insert(3, pointer(&Mutability::Immutable));
    program.functions[0].1.param_types[3] = pointer(&Mutability::Immutable);
    let (ctx, immutable) = module(&program);
    invalid(
        &ctx,
        immutable,
        "through a mutable `Pointer` or `!lit.ref` of it",
    );
}

/// PD3: a destroy at a `Bool` index.
#[test]
fn a_destroy_at_another_index_type_is_refused() {
    let mut program = destroys();
    let function = &mut program.functions[0].1;
    function.body.instrs = vec![MirInstr::PointerStorageDestroy {
        dest: Reg(8),
        pointer: Reg(3),
        index: Reg(10),
        element: Ty::int(),
        destructor: None,
    }];
    function.entry_regs.push(Reg(10));
    function.param_types.push(Ty::bool());
    function.owned_params.push(false);
    function.deinit_params.push(false);
    function.ref_params.push(false);
    function.n_params += 1;
    function.n_regs = 11;
    function.reg_types.insert(10, Ty::bool());
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "takes an `Int` index and yields `None`");
}

/// PD4: a member binding compile-time arguments, and one the module does
/// not know.
#[test]
fn a_destroy_of_a_bad_member_is_refused() {
    let member = |ctx: &Context, symbol: &str, arguments| FuncSymbolAttr {
        symbol: symbol.to_string(),
        arguments,
        signature: import_type(ctx, &Ty::int()).unwrap(),
    };
    let (ctx, module) = edited::<PointerDestroyOp>(&destroys(), |ctx, op| {
        let argument = PayloadTyArg::Ty(import_type(ctx, &Ty::int()).unwrap());
        let member = member(ctx, "I.__deinit__", vec![argument]);
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_CALLEE.clone(), member);
    });
    invalid(
        &ctx,
        module,
        "`mojito.pointer_destroy`'s member `I.__deinit__` binds compile-time arguments",
    );
    let (ctx, module) = edited::<PointerDestroyOp>(&destroys(), |ctx, op| {
        let member = member(ctx, "T.__deinit__", Vec::new());
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_CALLEE.clone(), member);
    });
    invalid(
        &ctx,
        module,
        "`mojito.pointer_destroy` names `T.__deinit__`, which the module neither defines nor links",
    );
}

/// A subscript, which MIR lowering names as the call of its accessor and
/// so no lowered body holds, is refused on import, by name.
#[test]
fn a_subscript_is_refused_on_import() {
    let mut program = destroys();
    program.functions[0].1.body.instrs = vec![MirInstr::MultiIndex {
        dest: Reg(8),
        object: Reg(0),
        args: vec![MirSubscriptArg::Index(Reg(1))],
        call: None,
    }];
    refused(
        &program,
        "`index.multi` is never in `elaborated_mir`'s own bodies",
    );
}
