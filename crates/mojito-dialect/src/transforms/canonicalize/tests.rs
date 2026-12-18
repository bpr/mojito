//! What the pass tests of `tests/mir_passes/canonicalize` do not spell: a
//! fold to a value of another type, which MIR's pass applies whoever reads
//! the result but where a region exit carries a reference made mutable.

use pliron::op::Op;
use pliron::operation::{Operation, verify_operation};
use pliron::pass::AnalysisManager;

use mojito_mir::mir::{LoopLabel, MirBlock, MirInstr, MirTerm, Reg};
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::types::{AddressSpaceSlot, Ty, storage_ty};

use crate::kgen::call::tests::{body, module, program};
use crate::mojito::memory::PointerConvertOp;
use crate::rewriter::nested_ops;
use crate::transforms::pass_named;

/// How many conversions the pass leaves in
/// `f(%r0: !lit.ref<scalar<index>, static>, %r6: !kgen.pointer<scalar<index>>,
/// %r7: scalar<index>) -> scalar<index>`, whose body is `instrs`,
/// `references` its registers of an untracked origin's immutable reference
/// and `mutable` those of its mutable one, returning `%r5`.
fn conversions_left(references: &[u32], mutable: &[u32], instrs: Vec<MirInstr>) -> usize {
    let element = storage_ty(&Ty::int());
    let reference = |origin, mutability| {
        Ty::lit_ref(RefTy {
            referent: element.clone(),
            origin,
            mutability,
            address_space: AddressSpaceSlot::Known(0),
        })
    };
    let untracked = reference(Origin::Untracked { mutable: false }, Mutability::Immutable);
    let untracked_mutable = reference(Origin::Untracked { mutable: true }, Mutability::Mutable);
    let mut defined: Vec<_> = references
        .iter()
        .map(|reg| (*reg, untracked.clone()))
        .chain(mutable.iter().map(|reg| (*reg, untracked_mutable.clone())))
        .collect();
    defined.push((5, element.clone()));
    let entry = [
        (0, reference(Origin::Static, Mutability::Immutable)),
        (
            6,
            Ty::kgen_pointer(element.clone(), AddressSpaceSlot::Known(0)),
        ),
        (7, element),
    ];
    let function = body(&entry, &defined, instrs, MirTerm::Return(Some(Reg(5))));
    let (mut ctx, module) = module(&program(function, Vec::new()));
    let module = module.get_operation();
    verify_operation(module, &ctx).unwrap();
    let mut pass = (pass_named(super::PASS_NAME).unwrap().build)(&[]);
    pass.run(module, &mut ctx, &mut AnalysisManager::default())
        .unwrap();
    verify_operation(module, &ctx).unwrap();
    nested_ops(&ctx, module)
        .into_iter()
        .filter(|op| Operation::is_op::<PointerConvertOp>(*op, &ctx))
        .count()
}

const fn convert(dest: u32, value: u32) -> MirInstr {
    MirInstr::PointerConvert {
        dest: Reg(dest),
        value: Reg(value),
    }
}

const fn load(pointer: u32) -> MirInstr {
    MirInstr::PopLoad {
        dest: Reg(5),
        pointer: Reg(pointer),
    }
}

/// `%r4 = loop(%r3 = operand) { store %r7, %r6; break value }`, which the
/// store keeps a loop.
fn carried(operand: u32, value: u32) -> MirInstr {
    let label = Some(LoopLabel(0));
    MirInstr::Loop {
        label,
        operands: vec![Reg(operand)],
        args: vec![Reg(3)],
        results: vec![Reg(4)],
        body: Box::new(MirBlock {
            instrs: mojito_mir::mir::unlocated(vec![MirInstr::PopStore {
                value: Reg(7),
                pointer: Reg(6),
            }]),
            term: MirTerm::Break {
                label,
                values: vec![Reg(value)],
            },
        }),
    }
}

/// A load reads through either address.
#[test]
fn a_conversion_only_a_load_reads_goes() {
    assert_eq!(conversions_left(&[1], &[], vec![convert(1, 0), load(1)]), 0);
}

/// A control-flow edge compares its types once their origins are erased,
/// as upstream's compares the types `LowerLIT` leaves, so a conversion
/// between two origins goes whether the edge enters the region or leaves
/// it.
#[test]
fn a_conversion_an_edge_carries_goes() {
    let entering = vec![convert(1, 0), carried(1, 3), load(4)];
    assert_eq!(conversions_left(&[1, 3, 4], &[], entering), 0);
    let leaving = vec![convert(1, 0), convert(2, 0), carried(1, 2), load(4)];
    assert_eq!(conversions_left(&[1, 2, 3, 4], &[], leaving), 0);
}

/// A chain of conversions an edge carries goes whole.
#[test]
fn a_conversion_an_edge_carries_through_a_fold_goes() {
    let chained = vec![convert(1, 0), convert(2, 1), carried(2, 3), load(4)];
    assert_eq!(conversions_left(&[1, 2, 3, 4], &[], chained), 0);
}

/// A reference made mutable that a region exit carries stays, as MIR's
/// pass keeps it: the edge tells a reference's mutability apart.
#[test]
fn a_reference_made_mutable_an_edge_carries_stays() {
    let leaving = vec![convert(1, 0), convert(2, 0), carried(1, 2), load(4)];
    assert_eq!(conversions_left(&[1, 3], &[2, 4], leaving), 1);
}
