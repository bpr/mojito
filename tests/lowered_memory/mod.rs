//! A program whose `main` routes its call's arguments through upstream's
//! lowered memory ops (`pop.stack_allocation`, `kgen.struct.gep`,
//! `pop.store`, `pop.load`, `pop.variant.discr_gep`,
//! `pop.variant.bitcast`, and the allocations' lifetime markers), which no
//! lowering emits yet: the VM runs it through the artifact path and prints
//! what the source prints.

use mojito::ct::{CtLane, CtValue};
use mojito::mir::{Const, MirFunction, MirInstr, MirProgram, Reg};
use mojito::types::{AddressSpaceSlot, Ty, TyKind, VariantIndex};

pub const SOURCE: &str = "\
def show(a: Int, b: Bool, t: Int):
    print(a, b, t)

def main():
    show(41, True, 7)
";

pub const OUTPUT: &str = "41 True 7\n";

/// `program`, its `main` storing `show`'s three arguments into a stack
/// allocated `(Int, Bool, Int)` through field GEPs, storing the `Bool` as
/// alternative 1 of a stack allocated `Variant[Int, Bool]` through its tag
/// and payload GEPs, and passing `show` the first field's load, the
/// variant's payload, and the last element of the whole tuple's load.
pub fn lowered(program: &MirProgram) -> MirProgram {
    let mut program = program.clone();
    let (_, main) = program
        .functions
        .iter_mut()
        .find(|(name, _)| name == "main")
        .expect("the program has a main");
    let (at, [a, b, t]) = main
        .body
        .instrs
        .iter()
        .enumerate()
        .find_map(|(at, instruction)| match &**instruction {
            MirInstr::Call { func, args, .. } if func.0.as_str() == "show" => {
                Some((at, <[Reg; 3]>::try_from(args.as_slice()).ok()?))
            }
            _ => None,
        })
        .expect("main calls show with three arguments");
    let ty = |reg: Reg| main.reg_types[&reg.0].clone();
    let (int, boolean) = (ty(a), ty(b));
    let tuple: Ty = TyKind::Tuple(vec![int.clone(), boolean.clone(), int.clone()]).into();
    let variant: Ty = TyKind::Variant(vec![int.clone(), boolean.clone()]).into();
    let tag = mojito::types::kgen_simd_ty(mojito::ast::Dtype::UInt32, 1);
    let fresh = |main: &mut MirFunction, ty: Ty| {
        let reg = Reg(main.n_regs);
        main.n_regs += 1;
        main.reg_types.insert(reg.0, ty);
        reg
    };
    let pointer = |ty: &Ty| Ty::kgen_pointer(ty.clone(), AddressSpaceSlot::GENERIC);
    let slots = fresh(main, pointer(&tuple));
    let fields = [&int, &boolean, &int].map(|field| fresh(main, pointer(field)));
    let first = fresh(main, int.clone());
    let flag = fresh(main, boolean.clone());
    let storage = fresh(main, pointer(&variant));
    let tag_address = fresh(main, pointer(&tag));
    let tag_value = fresh(main, tag);
    let payload_address = fresh(main, pointer(&boolean));
    let held = fresh(main, variant);
    let payload = fresh(main, boolean);
    let whole = fresh(main, tuple);
    let last = fresh(main, int);
    let mut lowered = vec![
        MirInstr::StackAllocation {
            dest: slots,
            name: Some("x".into()),
        },
        MirInstr::StackAllocLifetimeStart {
            values: vec![slots],
        },
    ];
    lowered.extend(
        fields
            .iter()
            .enumerate()
            .map(|(index, dest)| MirInstr::StructGep {
                dest: *dest,
                container: slots,
                index: mojito::types::FieldIndex::Known(index),
            }),
    );
    lowered.extend(
        [a, b, t]
            .into_iter()
            .zip(fields)
            .map(|(value, pointer)| MirInstr::PopStore { value, pointer }),
    );
    lowered.extend([
        MirInstr::PopLoad {
            dest: first,
            pointer: fields[0],
        },
        MirInstr::PopLoad {
            dest: flag,
            pointer: fields[1],
        },
        MirInstr::StackAllocation {
            dest: storage,
            name: None,
        },
        MirInstr::StackAllocLifetimeStart {
            values: vec![storage],
        },
        MirInstr::VariantDiscrGep {
            dest: tag_address,
            variant: storage,
        },
        MirInstr::Const {
            dest: tag_value,
            k: Const::Value(CtValue::Simd {
                dtype: mojito::ast::Dtype::UInt32,
                lanes: vec![CtLane::Int(1)],
            }),
        },
        MirInstr::PopStore {
            value: tag_value,
            pointer: tag_address,
        },
        MirInstr::VariantBitcast {
            dest: payload_address,
            variant: storage,
            index: VariantIndex::Known(1),
        },
        MirInstr::PopStore {
            value: flag,
            pointer: payload_address,
        },
        MirInstr::PopLoad {
            dest: held,
            pointer: storage,
        },
        MirInstr::VariantGet {
            dest: payload,
            variant: held,
            index: VariantIndex::Known(1),
        },
        MirInstr::PopLoad {
            dest: whole,
            pointer: slots,
        },
        MirInstr::StructExtract {
            dest: last,
            base: whole,
            index: Const::Int(2),
        },
        MirInstr::StackAllocLifetimeEnd {
            values: vec![slots, storage],
        },
    ]);
    if let MirInstr::Call { args, .. } = &mut *main.body.instrs[at] {
        *args = vec![first, payload, last];
    }
    main.body.splice_for(at..at, at, lowered);
    program
}
