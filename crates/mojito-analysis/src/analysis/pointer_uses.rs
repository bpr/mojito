//! The users of each register of a lowered body, by how each uses it: the
//! use lists upstream's `SROA`, `Mem2Reg`, and `StackReuse` walk from a
//! `pop.stack_allocation` (`alloc->getUsers()`), and from the GEPs,
//! offsets, loads, and bitcasts of its address.

use mojito_mir::mir::verify::instruction_result_regs;
use mojito_mir::mir::{
    Const, ErrorSlot, MirBlock, MirFunction, MirInstr, Reg, instruction_regions_mut,
    instruction_regs_mut, terminator_regs,
};
use mojito_types::mlir::PopOp;
use mojito_types::types::{Ty, TyKind, erase_origins};
use std::collections::HashMap;

/// The element type of the `!kgen.pointer` `reg` holds in `function`.
pub(super) fn pointee(function: &MirFunction, reg: Reg) -> Option<Ty> {
    match function.reg_types.get(&reg.0)?.kind() {
        TyKind::KgenPointer { element, .. } => Some(element.clone()),
        _ => None,
    }
}

/// Whether `reg` holds a value of `ty` in `function`, origins aside, as
/// upstream's lowered types carry none.
pub(super) fn typed(function: &MirFunction, reg: Reg, ty: &Ty) -> bool {
    function
        .reg_types
        .get(&reg.0)
        .is_some_and(|found| erase_origins(found) == erase_origins(ty))
}

/// How one instruction uses a register.
#[derive(Debug, Clone)]
pub(super) enum PointerUse {
    /// `pop.load` through it into `dest`.
    Load { dest: Reg },
    /// `pop.store` of `value` through it.
    Store { value: Reg },
    /// `kgen.struct.gep` of its field `index` into `dest`.
    StructGep { dest: Reg, index: usize },
    /// `pop.array.gep` of the element the register `index` names into
    /// `dest`.
    ArrayGep { dest: Reg, index: Reg },
    /// `pop.pointer.bitcast` of it into `dest`.
    Bitcast { dest: Reg },
    /// `pop.offset` of it by the register `delta` into `dest`.
    Offset { dest: Reg, delta: Reg },
    /// `field.get` of its field `name` into `dest`: upstream's
    /// `kgen.struct.extract` of a declared struct's field.
    Field { dest: Reg, name: String },
    /// `struct.extract` or `pop.array.get` of its element `index`, when
    /// that is a closed index, into `dest`.
    Element { dest: Reg, index: Option<i64> },
    /// Any other read: a call's operand, a stored value, a terminator's,
    /// an error slot's address.
    Other,
}

/// The census of a lowered body: every register's uses, each beside the
/// region holding it, numbered in preorder from the body's own, 0; each
/// `pop.stack_allocation` in preorder beside its region; and each closed
/// `Int` or `index` constant by its register.
#[derive(Default)]
pub(super) struct Census {
    pub(super) uses: HashMap<u32, Vec<(usize, PointerUse)>>,
    pub(super) allocations: Vec<(Reg, usize)>,
    pub(super) constants: HashMap<u32, i64>,
}

impl Census {
    /// The census of `function`'s body. The function's own error slot is
    /// a use of its address, which a raise out of the function hands out.
    pub(super) fn of(function: &mut MirFunction) -> Self {
        let mut census = Self::default();
        if let Some(reg) = function.error_slot.and_then(ErrorSlot::address) {
            census.add(reg, 0, PointerUse::Other);
        }
        census.walk(&mut function.body, &mut 0);
        census
    }

    /// The uses of `reg`.
    pub(super) fn uses_of(&self, reg: Reg) -> &[(usize, PointerUse)] {
        self.uses.get(&reg.0).map_or(&[], Vec::as_slice)
    }

    /// The closed index `reg` holds, if a constant defines it.
    pub(super) fn constant(&self, reg: Reg) -> Option<i64> {
        self.constants.get(&reg.0).copied()
    }

    fn walk(&mut self, block: &mut MirBlock, next: &mut usize) {
        let region = *next;
        *next += 1;
        for instruction in &mut block.instrs {
            self.instruction(instruction, region);
            for held in instruction_regions_mut(instruction) {
                self.walk(held, next);
            }
        }
        for reg in terminator_regs(&block.term) {
            self.add(reg, region, PointerUse::Other);
        }
    }

    /// Record the uses `instruction`, in the region `region`, makes.
    fn instruction(&mut self, instruction: &mut MirInstr, region: usize) {
        let error = match &*instruction {
            MirInstr::Try { error, .. } => *error,
            other => other.raise_edge().map(|raises| raises.error),
        };
        if let Some(reg) = error.and_then(ErrorSlot::address) {
            self.add(reg, region, PointerUse::Other);
        }
        let (reg, used) = match &*instruction {
            MirInstr::StackAllocation { dest, .. } => {
                self.allocations.push((*dest, region));
                return;
            }
            MirInstr::Const {
                dest,
                k:
                    Const::Int(value)
                    | Const::Value(
                        mojito_types::ct::CtValue::Int(value)
                        | mojito_types::ct::CtValue::Index(value),
                    ),
            } => {
                self.constants.insert(dest.0, *value);
                return;
            }
            MirInstr::PopLoad { dest, pointer } => (*pointer, PointerUse::Load { dest: *dest }),
            MirInstr::PopStore { value, pointer } => {
                self.add(*value, region, PointerUse::Other);
                (*pointer, PointerUse::Store { value: *value })
            }
            MirInstr::StructGep {
                dest,
                container,
                index,
            } => (
                *container,
                PointerUse::StructGep {
                    dest: *dest,
                    index: *index,
                },
            ),
            MirInstr::ArrayGep { dest, array, index } => {
                self.add(*index, region, PointerUse::Other);
                (
                    *array,
                    PointerUse::ArrayGep {
                        dest: *dest,
                        index: *index,
                    },
                )
            }
            MirInstr::PointerBitcast { dest, value } => {
                (*value, PointerUse::Bitcast { dest: *dest })
            }
            MirInstr::Pop {
                dest,
                op: PopOp::Offset,
                operands,
                ..
            } if operands.len() == 2 => {
                self.add(operands[1], region, PointerUse::Other);
                (
                    operands[0],
                    PointerUse::Offset {
                        dest: *dest,
                        delta: operands[1],
                    },
                )
            }
            MirInstr::GetField { dest, base, field } => (
                *base,
                PointerUse::Field {
                    dest: *dest,
                    name: field.clone(),
                },
            ),
            MirInstr::StructExtract { dest, base, index } => (
                *base,
                PointerUse::Element {
                    dest: *dest,
                    index: index.index_attribute(),
                },
            ),
            MirInstr::ArrayGet { dest, array, index } => (
                *array,
                PointerUse::Element {
                    dest: *dest,
                    index: index.index_attribute(),
                },
            ),
            _ => {
                let mut results = Vec::new();
                instruction_result_regs(instruction, &mut results);
                for reg in instruction_regs_mut(instruction) {
                    if let Some(at) = results.iter().position(|result| result == reg) {
                        results.swap_remove(at);
                    } else {
                        let reg = *reg;
                        self.add(reg, region, PointerUse::Other);
                    }
                }
                return;
            }
        };
        self.add(reg, region, used);
    }

    fn add(&mut self, reg: Reg, region: usize, used: PointerUse) {
        self.uses.entry(reg.0).or_default().push((region, used));
    }
}
