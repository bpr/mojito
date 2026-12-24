//! Phase — standalone typed-MIR verification tests.
//!
//! The rules of a program before it is elaborated are the dialects'
//! verifiers' and `check-lifetimes`' (`tests/dialect_verifier/`,
//! `tests/dialect_passes/check-lifetimes/`). Left here are the rules MIR's
//! verifier holds of an elaborated program's LLVM intrinsic calls (R3503).

use mojito::CtValue;
use mojito::check_program;
use mojito::mir::verify::{verify, verify_concrete};
use mojito::mir::{Const, MirBlock, MirInstr, MirProgram};

fn expect_finding(prog: &MirProgram, needle: &str) {
    let errors = verify(prog);
    assert!(
        errors.iter().any(|error| error.contains(needle)),
        "expected a finding containing '{needle}', got {errors:?}"
    );
}

/// The MIR of `source`, linked with the bundled standard library.
fn lower_linked_source(source: &str) -> MirProgram {
    let linked =
        mojito::link_source(source, std::path::Path::new("verify_test.mojo")).expect("link");
    let program = mojito::elaborate(linked).expect("elaborate");
    let checked = check_program(&program).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    assert!(
        mir.invariant_errors.is_empty(),
        "valid source produced invalid MIR: {:?}",
        mir.invariant_errors
    );
    mir
}

/// Every instruction of `block` that holds no region, at any depth, in
/// order.
fn leaf_instructions_mut(block: &mut MirBlock) -> Vec<&mut MirInstr> {
    let mut leaves = Vec::new();
    for instruction in &mut block.instrs {
        if mojito::mir::instruction_regions(instruction).is_empty() {
            leaves.push(&mut instruction.instr);
        } else {
            for region in mojito::mir::instruction_regions_mut(instruction) {
                leaves.extend(leaf_instructions_mut(region));
            }
        }
    }
    leaves
}

#[test]
fn verifier_checks_llvm_intrinsic_calls() {
    let lowered = lower_linked_source(
        "def main():\n    var x = Int32(7)\n    print(__mlir_op.`pop.call_llvm_intrinsic`[intrin=\"llvm.ctpop\".value, _type=Int32, hasSideEffects=False.__mlir_i1__()](x))\n",
    );
    let with_call = |edit: &dyn Fn(&mut MirInstr)| {
        let mut mir = lowered.clone();
        let call = mir
            .functions
            .iter_mut()
            .filter(|(name, _)| name == "main")
            .flat_map(|(_, function)| leaf_instructions_mut(&mut function.body))
            .find(|instruction| matches!(instruction, MirInstr::CallLlvmIntrinsic { .. }))
            .expect("LLVM intrinsic call lowered");
        edit(call);
        mir
    };
    let concrete_finding = |mir: &MirProgram, needle: &str| {
        let errors = verify_concrete(mir);
        assert!(
            errors.iter().any(|error| error.contains(needle)),
            "expected a finding containing '{needle}', got {errors:?}"
        );
    };
    assert!(
        !verify_concrete(&lowered)
            .iter()
            .any(|error| error.contains("intrinsic") && error.contains("'main'")),
        "a closed call in the table is concrete"
    );
    concrete_finding(
        &with_call(&|call| {
            if let MirInstr::CallLlvmIntrinsic { intrinsic, .. } = call {
                *intrinsic = Const::Value(CtValue::KgenString("llvm.x86.sse.stmxcsr".to_string()));
            }
        }),
        "which is no LLVM intrinsic Mojito computes",
    );
    concrete_finding(
        &with_call(&|call| {
            if let MirInstr::CallLlvmIntrinsic { spread, .. } = call {
                *spread = Some(0);
            }
        }),
        "keeps an LLVM intrinsic call's pack spread",
    );
    expect_finding(
        &with_call(&|call| {
            if let MirInstr::CallLlvmIntrinsic { spread, .. } = call {
                *spread = Some(0);
            }
        }),
        "llvm.intrinsic spreads the non-pack Int32",
    );
}
