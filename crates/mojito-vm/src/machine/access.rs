//! The memory ops at run time: variable slots, places, references,
//! pointers, atomics, and the heap, each a load, a store, or an address
//! computed over the address space, as upstream's interpreter runs
//! `pop.load`, `pop.store`, and `kgen.struct.gep` after `LowerLIT`.
//!
//! An address a register holds is its 8 little-endian bytes. A typed
//! scalar load traps on a byte holding no value; an aggregate one copies
//! the bytes with their init mask, which a store carries back.

use super::lanes::Shape;
use super::load::{LaneSlot, Op, Slot};
use super::memory::{AddressSpace, AllocationKind, Held};
use super::place::{Base, Place, Step};
use super::registers::Block;
use crate::runtime::RuntimeError;
use mojito_types::mlir::{AtomicBinOp, AtomicOp, Lane, PopOp};

/// Run the memory op `op` over the register block `registers` of a frame
/// whose variable slots' storage, then its `pop.stack_allocation`s', is at
/// `variables`. `false` when `op` is
/// no memory op. Under compile-time `evaluating`, a typed scalar load of a
/// byte holding no value reads it as undefined instead of trapping, as the
/// pin's interpreter reads its emulated memory and LLVM's load yields
/// poison (an `out self` vector its initializer fills lane by lane).
pub(super) fn access(
    op: &Op,
    registers: &mut Block,
    variables: &[u64],
    memory: &mut AddressSpace,
    evaluating: bool,
) -> Result<bool, RuntimeError> {
    let typed = |checked: &bool| *checked && !evaluating;
    match op {
        Op::VarDeclare { var, size } => {
            if *size > 0 {
                memory.uninit(variables[*var as usize], *size)?;
            }
        }
        Op::VarStore { var, src } => store(memory, variables[*var as usize], registers, *src)?,
        Op::VarLoad {
            var,
            dest,
            checked,
            ends,
        } => load(
            memory,
            variables[*var as usize],
            registers,
            *dest,
            typed(checked),
            *ends,
        )?,
        Op::VarAddress { var, dest } => set_address(registers, *dest, variables[*var as usize]),
        Op::PlaceLoad {
            place,
            dest,
            checked,
            ends,
        } => {
            let address = place_address(place, registers, variables, memory)?;
            load(memory, address, registers, *dest, typed(checked), *ends)?;
        }
        Op::PlaceStore { place, src } => {
            let address = place_address(place, registers, variables, memory)?;
            store(memory, address, registers, *src)?;
        }
        Op::PlaceAddress { place, dest } => {
            let address = place_address(place, registers, variables, memory)?;
            set_address(registers, *dest, address);
        }
        Op::RefRead {
            reference,
            offset,
            dest,
            checked,
        } => {
            let address = advance(address_in(registers, *reference)?, *offset as i64);
            load(memory, address, registers, *dest, typed(checked), false)?;
        }
        Op::RefWrite { reference, value } => {
            let address = address_in(registers, *reference)?;
            store(memory, address, registers, *value)?;
        }
        Op::StackAllocation { site, size, dest } => {
            if *size > 0 {
                memory.uninit(variables[*site], *size)?;
            }
            set_address(registers, *dest, variables[*site]);
        }
        Op::Gep {
            pointer,
            offset,
            dest,
        } => {
            let address = address_in(registers, *pointer)?;
            set_address(registers, *dest, advance(address, *offset as i64));
        }
        Op::StoreToMem {
            src, align, dest, ..
        } => {
            let address = memory.allocate(AllocationKind::Comptime, src.size as u64, *align)?;
            store(memory, address, registers, *src)?;
            set_address(registers, *dest, address);
        }
        Op::Offset {
            pointer,
            delta,
            stride,
            dest,
        } => {
            let address = address_in(registers, *pointer)?;
            let delta = signed(registers, *delta);
            set_address(
                registers,
                *dest,
                advance(address, delta.wrapping_mul(*stride as i64)),
            );
        }
        Op::Atomic {
            op,
            reference,
            operands,
            value,
            dest,
            flag_offset,
        } => atomic(
            memory,
            registers,
            *op,
            (*reference, operands),
            (*value, *dest, *flag_offset),
        )?,
        Op::Alloc {
            size, align, dest, ..
        } => {
            let count =
                |operand: LaneSlot| match operand.shape.lane(&registers[operand.slot.range()], 0) {
                    Lane::Int(value) => u64::try_from(value).map_err(|_| {
                        RuntimeError::TypeError(
                            "vm: Pointer allocation count must be non-negative".to_string(),
                        )
                    }),
                    _ => Err(RuntimeError::TypeError(
                        "vm: mjrt_alloc takes integer operands".to_string(),
                    )),
                };
            let address = memory.allocate(AllocationKind::Heap, count(*size)?, count(*align)?)?;
            set_address(registers, *dest, address);
        }
        Op::Free { pointer } => {
            let address = address_in(registers, *pointer)?;
            // Null and the zero-size sentinels free nothing.
            if address != 0 {
                match memory.base(address)? {
                    (AllocationKind::Heap, 0) => {}
                    (AllocationKind::Heap, _) => memory.free(address, AllocationKind::Heap)?,
                    _ => {
                        return Err(RuntimeError::TypeError(
                            "vm: free requires a live allocation-base pointer".to_string(),
                        ));
                    }
                }
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// The address the register `slot` holds.
pub(super) fn address_in(registers: &Block, slot: Slot) -> Result<u64, RuntimeError> {
    registers[slot.range()]
        .try_into()
        .map(u64::from_le_bytes)
        .map_err(|_| {
            RuntimeError::Unsupported(format!(
                "vm: a {}-byte address, on a target whose addresses are 8 bytes",
                slot.size
            ))
        })
}

/// The address of `place` in a frame whose variable slots' storage is at
/// `variables`.
pub(super) fn place_address(
    place: &Place,
    registers: &Block,
    variables: &[u64],
    memory: &AddressSpace,
) -> Result<u64, RuntimeError> {
    let mut address = match place.base {
        Base::Slot(var) => variables[var as usize],
        Base::Handle(var) => stored_address(memory, variables[var as usize])?,
    };
    for step in &place.steps {
        address = match *step {
            Step::Offset(bytes) => advance(address, bytes as i64),
            Step::Deref => stored_address(memory, address)?,
            Step::Index { index, stride, len } => {
                let index = signed(registers, index);
                if let Some(len) = len {
                    crate::runtime::bounds_check(index, len, "pack")?;
                }
                advance(address, index.wrapping_mul(stride as i64))
            }
            Step::Variant {
                tag,
                payload_offset,
            } => {
                let held = u32::from_le_bytes(
                    memory.read_init(address, 4)?.try_into().unwrap_or_default(),
                );
                if held != tag {
                    return Err(RuntimeError::TypeError(format!(
                        "Variant holds alternative {held}, not {tag}"
                    )));
                }
                advance(address, payload_offset as i64)
            }
        };
    }
    Ok(address)
}

/// A load of `dest`'s bytes from `address`, every byte holding a value
/// when `checked`, ending the value when `ends`.
fn load(
    memory: &mut AddressSpace,
    address: u64,
    registers: &mut Block,
    dest: Slot,
    checked: bool,
    ends: bool,
) -> Result<(), RuntimeError> {
    if dest.size == 0 {
        return Ok(());
    }
    let held = if checked {
        Held::init(memory.read_init(address, dest.size)?.to_vec())
    } else {
        memory.read_held(address, dest.size)?
    };
    registers.put_at(dest.offset, &held);
    if ends {
        memory.uninit(address, dest.size)?;
    }
    Ok(())
}

/// A store of the register `src`'s bytes at `address`.
fn store(
    memory: &mut AddressSpace,
    address: u64,
    registers: &Block,
    src: Slot,
) -> Result<(), RuntimeError> {
    if src.size == 0 {
        return Ok(());
    }
    memory.write_held(address, &registers.held(src))
}

/// An atomic access through the address `reference` holds. One thread
/// runs, so an ordering and a scope order nothing it can observe.
fn atomic(
    memory: &mut AddressSpace,
    registers: &mut Block,
    op: AtomicOp,
    (reference, operands): (Option<Slot>, &[Slot]),
    (value, dest, flag_offset): (Option<LaneSlot>, Option<Slot>, usize),
) -> Result<(), RuntimeError> {
    let Some(reference) = reference else {
        return Ok(());
    };
    let address = address_in(registers, reference)?;
    let operand = |index: usize| -> Result<Vec<u8>, RuntimeError> {
        operands
            .get(index)
            .map(|slot| registers[slot.range()].to_vec())
            .ok_or_else(|| RuntimeError::TypeError(format!("'{}' lacks an operand", op.name())))
    };
    match op {
        AtomicOp::Fence => return Ok(()),
        AtomicOp::Store => return memory.write(address, &operand(0)?),
        _ => {}
    }
    let size = value.map_or(0, |value| value.slot.size);
    let old = memory.read_init(address, size)?.to_vec();
    let result = match op {
        AtomicOp::Fence | AtomicOp::Store | AtomicOp::Load => old,
        AtomicOp::Rmw(bin_op) => {
            let new = match (bin_op, value) {
                (AtomicBinOp::Xchg, _) => operand(0)?,
                (_, Some(value)) => combine(bin_op, value.shape, &old, &operand(0)?)?,
                (_, None) => {
                    return Err(RuntimeError::TypeError(
                        "'pop.atomic.rmw' of no value".into(),
                    ));
                }
            };
            memory.write(address, &new)?;
            old
        }
        AtomicOp::Cmpxchg { .. } => {
            let stored = old == operand(0)?;
            if stored {
                memory.write(address, &operand(1)?)?;
            }
            let mut result = old;
            result.resize(flag_offset + 1, 0);
            result[flag_offset] = u8::from(stored);
            result
        }
    };
    if let Some(dest) = dest {
        let bytes = &mut registers[dest.range()];
        let len = result.len().min(bytes.len());
        bytes[..len].copy_from_slice(&result[..len]);
    }
    Ok(())
}

/// The lanes of an `rmw`'s combination of the held `old` and `operand`.
fn combine(
    bin_op: AtomicBinOp,
    shape: Shape,
    old: &[u8],
    operand: &[u8],
) -> Result<Vec<u8>, RuntimeError> {
    let undefined = || {
        RuntimeError::TypeError(format!(
            "'pop.atomic.rmw' {} is not defined for {} lanes",
            bin_op.mnemonic(),
            shape.dtype.name()
        ))
    };
    let lanes = (0..shape.width)
        .map(|index| {
            let (a, b) = (shape.lane(old, index), shape.lane(operand, index));
            match (bin_op, a, b) {
                (AtomicBinOp::Add | AtomicBinOp::Sub, a, b) => {
                    let infix = if bin_op == AtomicBinOp::Add {
                        mojito_ast::ast::InfixOp::Add
                    } else {
                        mojito_ast::ast::InfixOp::Sub
                    };
                    mojito_types::mlir::binary_lane(infix, shape.dtype, a, b)
                        .map_err(|_| undefined())
                }
                (_, Lane::Int(a), Lane::Int(b)) => {
                    let pop = if bin_op == AtomicBinOp::Max {
                        PopOp::Max
                    } else {
                        PopOp::Min
                    };
                    mojito_types::mlir::pop_int_lane(pop, shape.dtype, &[a, b])
                        .map(Lane::Int)
                        .ok_or_else(undefined)
                }
                (_, Lane::Float(a), Lane::Float(b)) => {
                    let pop = if bin_op == AtomicBinOp::Max {
                        PopOp::Max
                    } else {
                        PopOp::Min
                    };
                    mojito_types::mlir::pop_float_lane(pop, shape.dtype, &[a, b])
                        .map(Lane::Float)
                        .ok_or_else(undefined)
                }
                _ => Err(undefined()),
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(shape.bytes(&lanes, old.len()))
}

/// The address stored at `address`.
fn stored_address(memory: &AddressSpace, address: u64) -> Result<u64, RuntimeError> {
    Ok(u64::from_le_bytes(
        memory.read_init(address, 8)?.try_into().unwrap_or_default(),
    ))
}

/// Write `address` into the register `dest`.
fn set_address(registers: &mut Block, dest: Slot, address: u64) {
    if dest.size == 8 {
        registers[dest.range()].copy_from_slice(&address.to_le_bytes());
    }
}

/// The signed 8-byte integer the register `slot` holds.
fn signed(registers: &Block, slot: Slot) -> i64 {
    i64::from_le_bytes(registers[slot.range()].try_into().unwrap_or_default())
}

/// `address` advanced by `bytes` within its allocation's offset word,
/// which wraps, so an address out of its allocation's bounds traps when
/// it is accessed, not when it is computed.
pub(super) const fn advance(address: u64, bytes: i64) -> u64 {
    let offset = (address as u32).wrapping_add(bytes as u32);
    (address & !0xffff_ffff) | offset as u64
}
