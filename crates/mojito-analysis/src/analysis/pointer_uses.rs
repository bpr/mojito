//! The users of each register of a lowered body, by how each uses it: the
//! use lists upstream's `SROA`, `Mem2Reg`, and `StackReuse` walk from a
//! `pop.stack_allocation` (`alloc->getUsers()`), and from the GEPs,
//! offsets, loads, and bitcasts of its address.

use mojito_mir::mir::{
    Const, ErrorSlot, MirBlock, MirFunction, MirInstr, Reg, instruction_read_regs_mut,
    instruction_regions_mut, terminator_regs,
};
use mojito_types::mlir::PopOp;
use mojito_types::types::{Ty, TyKind, lit_lowered_type};
use std::collections::HashMap;

/// The element type of the `!kgen.pointer` `reg` holds in `function`.
pub(super) fn pointee(function: &MirFunction, reg: Reg) -> Option<Ty> {
    match function.reg_types.get(&reg.0)?.kind() {
        TyKind::KgenPointer { element, .. } => Some(element.clone()),
        _ => None,
    }
}

/// Whether `reg` holds a value of `ty` in `function` as upstream's types
/// after `LowerLIT` see it: origins aside, and a reference as its pointer
/// ([`lit_lowered_type`]).
pub(super) fn typed(function: &MirFunction, reg: Reg, ty: &Ty) -> bool {
    function
        .reg_types
        .get(&reg.0)
        .is_some_and(|found| lit_lowered_type(found) == lit_lowered_type(ty))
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
    /// `pop.pointer.bitcast` or `pointer.convert` of it into `dest`: the
    /// same address at another pointer type, as `LowerLIT` makes a
    /// reference cast its operand.
    Bitcast { dest: Reg },
    /// `pop.offset` of it by the register `delta` into `dest`.
    Offset { dest: Reg, delta: Reg },
    /// `field.get` of its field `name` into `dest`: upstream's
    /// `kgen.struct.extract` of a declared struct's field.
    Field { dest: Reg, name: String },
    /// `struct.extract` or `pop.array.get` of its element `index`, when
    /// that is a closed index, into `dest`.
    Element { dest: Reg, index: Option<i64> },
    /// A `pop.stack_alloc.lifetime.start` or `.end` naming it, which
    /// upstream's passes admit beside an allocation's loads and stores and
    /// erase with it: no escape.
    Lifetime,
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
            MirInstr::StackAllocLifetimeStart { values }
            | MirInstr::StackAllocLifetimeEnd { values } => {
                for value in values {
                    self.add(*value, region, PointerUse::Lifetime);
                }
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
                index
                    .known()
                    .map_or(PointerUse::Other, |index| PointerUse::StructGep {
                        dest: *dest,
                        index,
                    }),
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
            MirInstr::PointerBitcast { dest, value } | MirInstr::PointerConvert { dest, value } => {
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
                let reads: Vec<Reg> = instruction_read_regs_mut(instruction)
                    .into_iter()
                    .map(|reg| *reg)
                    .collect();
                for reg in reads {
                    self.add(reg, region, PointerUse::Other);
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
