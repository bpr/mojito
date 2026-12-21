//! The memory ops: a hand-built MIR body MIR's verifier accepts
//! round-trips with every memory form, each op declares its core row's
//! effects, and each malformed op is refused with its diagnostic.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::r#type::Typed;

use mojito_ast::ast::Dtype;
use mojito_ir::effects::Effects;
use mojito_ir::{Const, Reg};
use mojito_mir::mir::{MirInstr, MirProgram, MirTerm};
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::types::{
    AddressSpaceSlot, ArraySize, FieldIndex, Ty, TyKind, kgen_simd_ty, storage_ty,
};

use super::{
    ATTR_KEY_COUNT, ATTR_KEY_MARKED_LIFETIMES, ArrayGepOp, GlobalConstantOp, LoadOp,
    PointerBitcastOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp, StackAllocationOp,
    StoreOp, index_attr,
};
use crate::effects::{op_effects, would_be_trivially_dead};
use crate::kgen::call::tests::{body, crosses, effects_cross, first, invalid, module, program};
use crate::kgen::conformance::ATTR_KEY_VALUE;
use crate::kgen::constant::{ConstantAttr, import_constant};
use crate::kgen::memory::{ATTR_KEY_INDEX, StructGepOp};
use crate::lit::pointer::RefToPointerOp;
use crate::mojito::memory::PointerConvertOp;
use crate::types::import_type;

fn space() -> AddressSpaceSlot {
    AddressSpaceSlot::Known(0)
}

fn address(element: Ty) -> Ty {
    Ty::kgen_pointer(element, space())
}

fn reference(referent: Ty) -> Ty {
    Ty::lit_ref(RefTy {
        referent,
        origin: Origin::Untracked { mutable: false },
        mutability: Mutability::Immutable,
        address_space: space(),
    })
}

fn pointer(element: Ty, mutability: &Mutability) -> Ty {
    Ty::pointer(
        element,
        Origin::Untracked {
            mutable: *mutability == Mutability::Mutable,
        },
        mutability,
        space(),
    )
}

fn pair() -> Ty {
    Ty::new(TyKind::Tuple(vec![Ty::int(), Ty::bool()]))
}

fn array() -> Ty {
    Ty::new(TyKind::PopArray {
        size: ArraySize::Known(4),
        element: Ty::int(),
    })
}

fn index() -> Ty {
    storage_ty(&Ty::int())
}

fn allocation(dest: u32, named: bool) -> MirInstr {
    MirInstr::StackAllocation {
        dest: Reg(dest),
        name: named.then(|| "x".to_string()),
    }
}

fn start(values: &[u32]) -> MirInstr {
    MirInstr::StackAllocLifetimeStart {
        values: values.iter().copied().map(Reg).collect(),
    }
}

fn end(values: &[u32]) -> MirInstr {
    MirInstr::StackAllocLifetimeEnd {
        values: values.iter().copied().map(Reg).collect(),
    }
}

fn load(dest: u32, pointer: u32) -> MirInstr {
    MirInstr::PopLoad {
        dest: Reg(dest),
        pointer: Reg(pointer),
    }
}

fn convert(dest: u32, value: u32) -> MirInstr {
    MirInstr::PointerConvert {
        dest: Reg(dest),
        value: Reg(value),
    }
}

fn global(dest: u32) -> MirInstr {
    MirInstr::GlobalConstant {
        dest: Reg(dest),
        value: Const::Int(7),
    }
}

fn bitcast(dest: u32, value: u32) -> MirInstr {
    MirInstr::PointerBitcast {
        dest: Reg(dest),
        value: Reg(value),
    }
}

fn gep(dest: u32, container: u32, index: usize) -> MirInstr {
    MirInstr::StructGep {
        dest: Reg(dest),
        container: Reg(container),
        index: FieldIndex::Known(index),
    }
}

/// `f(%r0: Int, %r1: index, %r2: ref Int) -> Int` over `defined`, holding
/// `instrs`, returning `%r0`.
fn memory(defined: &[(u32, Ty)], instrs: Vec<MirInstr>) -> MirProgram {
    program(
        body(
            &[(0, Ty::int()), (1, index()), (2, reference(Ty::int()))],
            defined,
            instrs,
            MirTerm::Return(Some(Reg(0))),
        ),
        Vec::new(),
    )
}

/// Every memory form: a named allocation whose value's lifetime starts,
/// is stored and loaded, and ends with another's, a field and an element
/// addressed, a bitcast of each kind, a conversion of each kind, loads
/// through a reference and a `Pointer`, and a global constant's address.
fn every_form() -> MirProgram {
    let immutable = Mutability::Immutable;
    memory(
        &[
            (3, address(Ty::int())),
            (4, Ty::int()),
            (5, address(pair())),
            (6, address(Ty::int())),
            (7, address(array())),
            (8, address(Ty::int())),
            (9, address(Ty::bool())),
            (10, address(Ty::int())),
            (11, reference(Ty::int())),
            (12, pointer(Ty::int(), &immutable)),
            (13, pointer(Ty::bool(), &immutable)),
            (14, Ty::int()),
            (15, Ty::int()),
            (16, address(Ty::int())),
            (17, address(Ty::int())),
        ],
        vec![
            allocation(3, true),
            start(&[3]),
            MirInstr::PopStore {
                value: Reg(0),
                pointer: Reg(3),
            },
            load(4, 3),
            allocation(5, false),
            gep(6, 5, 0),
            allocation(7, false),
            end(&[3, 5]),
            MirInstr::ArrayGep {
                dest: Reg(8),
                array: Reg(7),
                index: Reg(1),
            },
            bitcast(9, 8),
            convert(10, 2),
            convert(11, 3),
            convert(12, 3),
            bitcast(13, 12),
            load(14, 2),
            load(15, 12),
            convert(16, 12),
            global(17),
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

/// How many ops of `T` `program` imports to.
fn count<T: Op>(program: &MirProgram) -> usize {
    let (ctx, module) = module(program);
    let mut count = 0;
    let mut stack = vec![module.get_operation()];
    while let Some(op) = stack.pop() {
        count += usize::from(Operation::is_op::<T>(op, &ctx));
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
fn every_memory_form_round_trips() {
    crosses(&every_form());
    effects_cross(&every_form());
}

/// A conversion from a reference to the `!kgen.pointer` it is is
/// `lit.ref_to_pointer`; the conversions to a reference, to a `Pointer`,
/// and from one are the gap.
#[test]
fn only_a_reference_to_its_pointer_is_lit_ref_to_pointer() {
    assert_eq!(count::<RefToPointerOp>(&every_form()), 1);
    assert_eq!(count::<PointerConvertOp>(&every_form()), 3);
}

/// Each op declares its core row's effects, and only a store is kept when
/// nothing reads it.
#[test]
fn each_op_declares_its_core_rows_effects() {
    let (ctx, module) = module(&every_form());
    let root = module.get_operation();
    let effects = |op: Ptr<Operation>| {
        let declared = op_effects(&ctx, op);
        let op = Operation::get_op_dyn(op, &ctx);
        let side = pliron::op::op_cast::<dyn SideEffects>(op.as_ref())
            .expect("a dead-code answer")
            .has_side_effects(&ctx);
        (declared, side)
    };
    let expected = [
        (
            first::<StackAllocationOp>(&ctx, root),
            Effects::ALLOCATES,
            false,
        ),
        (
            first::<StackAllocLifetimeStartOp>(&ctx, root),
            Effects::ALLOCATES,
            true,
        ),
        (
            first::<StackAllocLifetimeEndOp>(&ctx, root),
            Effects::FREES,
            true,
        ),
        (first::<StoreOp>(&ctx, root), Effects::WRITES, true),
        (first::<LoadOp>(&ctx, root), Effects::READS, false),
        (first::<StructGepOp>(&ctx, root), Effects::PURE, false),
        (first::<ArrayGepOp>(&ctx, root), Effects::MAY_TRAP, false),
        (first::<PointerBitcastOp>(&ctx, root), Effects::PURE, false),
        (first::<RefToPointerOp>(&ctx, root), Effects::PURE, false),
        (first::<PointerConvertOp>(&ctx, root), Effects::PURE, false),
        (first::<GlobalConstantOp>(&ctx, root), Effects::PURE, false),
    ];
    for (op, declared, side) in expected {
        assert_eq!(effects(op.unwrap()), (declared, side));
    }
}

/// A lifetime marker's effects fall on each allocation it names, so one
/// naming none has none and is dead, as upstream's `getEffects` adds one
/// per operand.
#[test]
fn a_lifetime_marker_naming_no_allocation_is_dead() {
    let program = memory(&[], vec![start(&[]), end(&[])]);
    effects_cross(&program);
    let (ctx, module) = module(&program);
    let root = module.get_operation();
    for op in [
        first::<StackAllocLifetimeStartOp>(&ctx, root),
        first::<StackAllocLifetimeEndOp>(&ctx, root),
    ] {
        let op = op.unwrap();
        assert_eq!(op_effects(&ctx, op), Effects::PURE);
        assert!(would_be_trivially_dead(&ctx, op));
    }
}

/// A1.
#[test]
fn an_allocation_of_two_values_is_refused() {
    let (ctx, module) = edited::<StackAllocationOp>(&every_form(), |ctx, op| {
        let two = index_attr(ctx, 2);
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_COUNT.clone(), two);
    });
    invalid(&ctx, module, "allocates one value, not 2");
}

/// A2.
#[test]
fn an_allocation_yielding_no_pointer_is_refused() {
    let program = memory(&[(3, Ty::int())], vec![allocation(3, false)]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`pop.stack_allocation` yields a `!kgen.pointer`",
    );
}

/// A named variable's allocation is located at a `NameLoc` of its name,
/// and an unnamed one is not.
#[test]
fn a_named_allocation_is_located_at_its_name() {
    let (ctx, module) = module(&every_form());
    let named = |op: Ptr<Operation>| match op.deref(&ctx).loc() {
        pliron::location::Location::Named { name, .. } => Some(name.clone()),
        _ => None,
    };
    let root = module.get_operation();
    let allocation = first::<StackAllocationOp>(&ctx, root).expect("an allocation");
    assert_eq!(named(allocation), Some("x".to_string()));
    let unnamed = first::<StructGepOp>(&ctx, root)
        .and_then(|gep| gep.deref(&ctx).get_operand(0).defining_op())
        .expect("the unnamed allocation");
    assert_eq!(named(unnamed), None);
}

/// C1.
#[test]
fn a_global_constant_without_its_value_is_refused() {
    let (ctx, module) = edited::<GlobalConstantOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_VALUE);
    });
    invalid(&ctx, module, "`pop.global_constant` requires a");
}

/// C2.
#[test]
fn a_global_constant_yielding_no_pointer_is_refused() {
    let program = memory(&[(3, Ty::int())], vec![global(3)]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`pop.global_constant` yields a `!kgen.pointer`",
    );
}

/// C3: upstream's `PointerElementType<"result", "value">`.
#[test]
fn a_global_constant_of_another_type_is_refused() {
    let (ctx, module) = edited::<GlobalConstantOp>(&every_form(), |ctx, op| {
        let bool_ty = import_type(ctx, &Ty::bool()).unwrap();
        let ConstantAttr::Param(value) = import_constant(ctx, &Const::Bool(true), bool_ty)
            .unwrap()
            .value
        else {
            unreachable!("a closed constant is a parameter attribute")
        };
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_VALUE.clone(), value);
    });
    invalid(&ctx, module, "`pop.global_constant`'s value is a");
}

/// M1: upstream's `verifyLifetimeMarker`.
#[test]
fn a_marker_of_no_allocation_is_refused() {
    let program = memory(&[(3, address(Ty::int()))], vec![convert(3, 2), start(&[3])]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "operand 0 is no `pop.stack_allocation`");
}

/// M2: upstream's lifetime markers name only a marked allocation.
#[test]
fn a_marker_of_an_unmarked_allocation_is_refused() {
    let (ctx, module) = edited::<StackAllocationOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MARKED_LIFETIMES);
    });
    invalid(&ctx, module, "an allocation without `markedLifetimes`");
}

/// M3.
#[test]
fn a_marker_naming_an_allocation_twice_is_refused() {
    let program = memory(
        &[(3, address(Ty::int()))],
        vec![allocation(3, false), end(&[3, 3])],
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "names operand 1 twice");
}

/// L1.
#[test]
fn a_load_through_no_address_is_refused() {
    let program = memory(&[(3, Ty::int())], vec![load(3, 0)]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "accesses a `!kgen.pointer`, a `!lit.ref`, or a `Pointer`",
    );
}

/// L2: upstream's `PointerElementType`.
#[test]
fn a_load_of_another_type_is_refused() {
    let program = memory(&[(3, Ty::bool())], vec![load(3, 2)]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`pop.load`'s result is a");
}

/// S1: a store's value is typed as the element too.
#[test]
fn a_store_of_another_type_is_refused() {
    let program = memory(
        &[(3, address(Ty::bool()))],
        vec![
            allocation(3, false),
            MirInstr::PopStore {
                value: Reg(0),
                pointer: Reg(3),
            },
        ],
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`pop.store`'s value is a");
}

/// G1.
#[test]
fn an_element_address_into_no_array_is_refused() {
    let program = memory(
        &[(3, address(Ty::int())), (4, address(Ty::int()))],
        vec![
            allocation(3, false),
            MirInstr::ArrayGep {
                dest: Reg(4),
                array: Reg(3),
                index: Reg(1),
            },
        ],
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "indexes a `!kgen.pointer` to a `!pop.array`");
}

/// G2.
#[test]
fn an_element_address_at_an_int_is_refused() {
    let program = memory(
        &[(3, address(array())), (4, address(Ty::int()))],
        vec![
            allocation(3, false),
            MirInstr::ArrayGep {
                dest: Reg(4),
                array: Reg(3),
                index: Reg(0),
            },
        ],
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`pop.array_gep`'s index is a");
}

/// G3.
#[test]
fn an_element_address_of_another_type_is_refused() {
    let program = memory(
        &[(3, address(array())), (4, address(Ty::bool()))],
        vec![
            allocation(3, false),
            MirInstr::ArrayGep {
                dest: Reg(4),
                array: Reg(3),
                index: Reg(1),
            },
        ],
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "yields a `!kgen.pointer` to its element");
}

/// B1.
#[test]
fn a_bitcast_between_kinds_is_refused() {
    let program = memory(
        &[
            (3, address(Ty::int())),
            (4, pointer(Ty::int(), &Mutability::Immutable)),
        ],
        vec![allocation(3, false), bitcast(4, 3)],
    );
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "retypes a `!kgen.pointer` or a `Pointer` to its own kind",
    );
}

/// B2.
#[test]
fn a_bitcast_changing_mutability_is_refused() {
    let program = memory(
        &[
            (3, address(Ty::int())),
            (4, pointer(Ty::int(), &Mutability::Immutable)),
            (5, pointer(Ty::bool(), &Mutability::Mutable)),
        ],
        vec![allocation(3, false), convert(4, 3), bitcast(5, 4)],
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "changes the origin's mutability");
}

/// T1.
#[test]
fn a_field_address_through_no_pointer_is_refused() {
    let program = memory(&[(3, address(Ty::int()))], vec![gep(3, 0, 0)]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "expects a `!kgen.pointer` operand");
}

/// T2.
#[test]
fn a_field_address_yielding_no_pointer_is_refused() {
    let program = memory(
        &[(3, address(pair())), (4, Ty::int())],
        vec![allocation(3, false), gep(4, 3, 0)],
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`kgen.struct_gep` yields a `!kgen.pointer`");
}

/// T3.
#[test]
fn a_field_address_without_its_index_is_refused() {
    let (ctx, module) = edited::<StructGepOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_INDEX);
    });
    invalid(&ctx, module, "`kgen.struct_gep` carries its `index`");
}

/// T4.
#[test]
fn a_field_address_into_no_struct_is_refused() {
    let program = memory(
        &[(3, address(Ty::index())), (4, address(Ty::int()))],
        vec![allocation(3, false), gep(4, 3, 0)],
    );
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "expects a pointer to a struct or parametric type",
    );
}

/// T5.
#[test]
fn a_field_address_out_of_bounds_is_refused() {
    let program = memory(
        &[(3, address(pair())), (4, address(Ty::int()))],
        vec![allocation(3, false), gep(4, 3, 2)],
    );
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "struct field index 2 is out of bounds for struct with 2 elements",
    );
}

/// T6.
#[test]
fn a_field_address_of_another_type_is_refused() {
    let program = memory(
        &[(3, address(pair())), (4, address(Ty::int()))],
        vec![allocation(3, false), gep(4, 3, 1)],
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "does not match struct element type");
}

/// P1.
#[test]
fn a_pointer_of_no_reference_is_refused() {
    let (mut ctx, module) = module(&every_form());
    let op = first::<RefToPointerOp>(&ctx, module.get_operation()).unwrap();
    let store = first::<StoreOp>(&ctx, module.get_operation()).unwrap();
    let int = store.deref(&ctx).get_operand(0);
    let result = op.deref(&ctx).get_result(0).get_type(&ctx);
    RefToPointerOp::new(&mut ctx, int, result)
        .get_operation()
        .insert_after(&ctx, op);
    invalid(&ctx, module, "`lit.ref_to_pointer` takes a `!lit.ref`");
}

/// P2: upstream's `RefPointerType`.
#[test]
fn a_reference_to_another_pointer_is_refused() {
    let (mut ctx, module) = module(&every_form());
    let op = first::<RefToPointerOp>(&ctx, module.get_operation()).unwrap();
    let reference = op.deref(&ctx).get_operand(0);
    let other = crate::types::import_type(&ctx, &address(Ty::bool())).unwrap();
    RefToPointerOp::new(&mut ctx, reference, other)
        .get_operation()
        .insert_after(&ctx, op);
    invalid(&ctx, module, "`lit.ref_to_pointer` of");
}

/// C1.
#[test]
fn a_conversion_of_no_address_is_refused() {
    let program = memory(&[(3, address(Ty::int()))], vec![convert(3, 0)]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "is not among `Pointer`, `!kgen.pointer`, and `!lit.ref`",
    );
}

/// C2: the gap stands only for what `lit.ref_to_pointer` does not.
#[test]
fn a_gap_conversion_lit_ref_to_pointer_holds_is_refused() {
    let (mut ctx, module) = module(&every_form());
    let op = first::<RefToPointerOp>(&ctx, module.get_operation()).unwrap();
    let reference = op.deref(&ctx).get_operand(0);
    let result = op.deref(&ctx).get_result(0).get_type(&ctx);
    PointerConvertOp::new(&mut ctx, reference, result)
        .get_operation()
        .insert_after(&ctx, op);
    invalid(&ctx, module, "to its pointer is `lit.ref_to_pointer`");
}

/// The index of a field address crosses as an integer, and a
/// `kgen.struct_gep` over a scalar's one `!kgen.simd` field is accepted.
#[test]
fn a_field_address_into_a_scalar_round_trips() {
    let scalar = kgen_simd_ty(Dtype::Int, 1);
    let program = memory(
        &[(3, address(Ty::int())), (4, address(scalar))],
        vec![allocation(3, false), gep(4, 3, 0)],
    );
    crosses(&program);
}
