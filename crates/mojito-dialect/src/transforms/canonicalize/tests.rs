//! What the pass tests of `tests/mir_passes/canonicalize` do not spell: a
//! fold to a value of another type, which MIR's pass applies whoever reads
//! the result.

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
/// %r7: scalar<index>) -> scalar<index>`, whose body is `instrs`, `references` its registers of an untracked origin's reference,
/// returning `%r5`.
fn conversions_left(references: &[u32], instrs: Vec<MirInstr>) -> usize {
    let element = storage_ty(&Ty::int());
    let reference = |origin| {
        Ty::lit_ref(RefTy {
            referent: element.clone(),
            origin,
            mutability: Mutability::Immutable,
            address_space: AddressSpaceSlot::Known(0),
        })
    };
    let untracked = reference(Origin::Untracked { mutable: false });
    let mut defined: Vec<_> = references
        .iter()
        .map(|reg| (*reg, untracked.clone()))
        .collect();
    defined.push((5, element.clone()));
    let entry = [
        (0, reference(Origin::Static)),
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
    assert_eq!(conversions_left(&[1], vec![convert(1, 0), load(1)]), 0);
}

/// The argument or result a control-flow edge defines has the type of the
/// value the edge carries. The argument only `leaving` gives a value goes,
/// with its operand.
#[test]
fn a_conversion_an_edge_carries_stays() {
    let entering = vec![convert(1, 0), carried(1, 3), load(4)];
    assert_eq!(conversions_left(&[1, 3, 4], entering), 1);
    let leaving = vec![convert(1, 0), convert(2, 0), carried(1, 2), load(4)];
    assert_eq!(conversions_left(&[1, 2, 3, 4], leaving), 1);
}

/// A conversion to its operand's own type goes even there, and the one it
/// reads then stays.
#[test]
fn a_conversion_an_edge_carries_through_a_fold_stays() {
    let chained = vec![convert(1, 0), convert(2, 1), carried(2, 3), load(4)];
    assert_eq!(conversions_left(&[1, 2, 3, 4], chained), 1);
}
