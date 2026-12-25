//! The VM's emulated address space: upstream's interpreter keeps one for its
//! loads and stores. The engine's allocations are a frame's
//! `pop.stack_allocation`s, the heap (`mjrt_alloc`), read-only constants
//! (interned literal text and materialized constant arrays), compile-time
//! memory (`mojito.store_to_mem`), and each function's code
//! (`docs/vm-memory-plan.md`).
//!
//! An address is `allocation_id << 32 | byte_offset`. Id 0 is null, and ids
//! are never reused, so a stale address always names a dead allocation.
//! Each allocation holds its bytes, a per-byte init mask, its kind, and
//! whether it is live. Every trap keeps the category the VM's value model
//! before it reported, which `docs/native-abi.md`'s trap categories name.

use crate::runtime::RuntimeError;

/// What an allocation is, which decides who frees it and whether it may
/// be read or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AllocationKind {
    /// A frame's `pop.stack_allocation`, freed when the frame exits.
    Stack,
    /// `mjrt_alloc`'s, freed by `mjrt_free`.
    Heap,
    /// Read-only constant data: a literal's interned text, or a constant
    /// array the materializer wrote. Never freed.
    Constant,
    /// `mojito.store_to_mem`'s, never freed.
    Comptime,
    /// One per function: a function value holds its address, and its
    /// bytes cannot be read or written.
    Code,
}

/// A value's bytes with the init mask that says which of them hold a
/// value: what a load of an aggregate carries out of memory, a register
/// holds, and a store or a call carries back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Held {
    pub(super) bytes: Vec<u8>,
    pub(super) init: Vec<bool>,
}

impl Held {
    /// `bytes`, every one holding a value.
    pub(super) fn init(bytes: Vec<u8>) -> Self {
        let init = vec![true; bytes.len()];
        Self { bytes, init }
    }
}

/// The allocation table: every allocation the run has made, live or dead,
/// by id less one.
#[derive(Default)]
pub(super) struct AddressSpace {
    allocations: Vec<Allocation>,
}

impl AddressSpace {
    /// A new live allocation of `size` uninitialized bytes aligned to
    /// `align`, and its base address.
    pub(super) fn allocate(
        &mut self,
        kind: AllocationKind,
        size: u64,
        align: u64,
    ) -> Result<u64, RuntimeError> {
        if align == 0 || !align.is_power_of_two() {
            return Err(RuntimeError::TypeError(
                "vm: Pointer allocation alignment must be a positive power of two".to_string(),
            ));
        }
        let size = usize::try_from(size)
            .ok()
            .filter(|size| u32::try_from(*size).is_ok())
            .ok_or_else(|| {
                RuntimeError::TypeError(format!(
                    "vm: an allocation of {size} bytes exceeds the address space"
                ))
            })?;
        let id = u64::try_from(self.allocations.len() + 1)
            .ok()
            .filter(|id| u32::try_from(*id).is_ok())
            .ok_or_else(|| {
                RuntimeError::Unsupported("vm: the allocation table is full".to_string())
            })?;
        self.allocations.push(Allocation {
            bytes: vec![0; size],
            init: vec![0; size.div_ceil(64)],
            kind,
            live: true,
        });
        Ok(id << 32)
    }

    /// A new read-only `Constant` allocation of `align` holding `held`, and
    /// its base address.
    pub(super) fn constant(&mut self, held: &Held, align: u64) -> Result<u64, RuntimeError> {
        let address = self.allocate(AllocationKind::Constant, held.bytes.len() as u64, align)?;
        let allocation = self.allocation_mut(address)?;
        allocation.bytes.copy_from_slice(&held.bytes);
        for (byte, init) in held.init.iter().enumerate() {
            allocation.set_init(byte, *init);
        }
        Ok(address)
    }

    /// End the allocation whose base `address` is, of kind `kind`.
    pub(super) fn free(&mut self, address: u64, kind: AllocationKind) -> Result<(), RuntimeError> {
        if offset_of(address) != 0 {
            return Err(RuntimeError::TypeError(
                "vm: free requires a live allocation-base pointer".to_string(),
            ));
        }
        let allocation = self.allocation_mut(address)?;
        if !allocation.live {
            return Err(RuntimeError::TypeError(
                "vm: double free of Pointer allocation".to_string(),
            ));
        }
        if allocation.kind != kind {
            return Err(RuntimeError::TypeError(
                "vm: free requires a live allocation-base pointer".to_string(),
            ));
        }
        allocation.live = false;
        allocation.bytes = Vec::new();
        allocation.init = Vec::new();
        Ok(())
    }

    /// Store `bytes` at `address`, initializing them.
    pub(super) fn write(&mut self, address: u64, bytes: &[u8]) -> Result<(), RuntimeError> {
        let start = self.writable(address, bytes.len())?;
        let allocation = self.allocation_mut(address)?;
        allocation.bytes[start..start + bytes.len()].copy_from_slice(bytes);
        (start..start + bytes.len()).for_each(|byte| allocation.set_init(byte, true));
        Ok(())
    }

    /// The `len` bytes at `address` with which of them hold a value: an
    /// aggregate's load, which carries the init mask.
    pub(super) fn read_held(&self, address: u64, len: usize) -> Result<Held, RuntimeError> {
        let (allocation, start) = self.readable(address, len)?;
        Ok(Held {
            bytes: allocation.bytes[start..start + len].to_vec(),
            init: (start..start + len)
                .map(|byte| allocation.is_init(byte))
                .collect(),
        })
    }

    /// Store `held` at `address`, each byte holding a value where `held`'s
    /// does.
    pub(super) fn write_held(&mut self, address: u64, held: &Held) -> Result<(), RuntimeError> {
        let len = held.bytes.len();
        let start = self.writable(address, len)?;
        let allocation = self.allocation_mut(address)?;
        allocation.bytes[start..start + len].copy_from_slice(&held.bytes);
        for (byte, init) in (start..start + len).zip(&held.init) {
            allocation.set_init(byte, *init);
        }
        Ok(())
    }

    /// The `len` bytes at `address`, each of which must hold a value: a
    /// typed scalar read, which traps on an uninitialized byte.
    pub(super) fn read_init(&self, address: u64, len: usize) -> Result<&[u8], RuntimeError> {
        let (allocation, start) = self.readable(address, len)?;
        if (start..start + len).any(|byte| !allocation.is_init(byte)) {
            return Err(RuntimeError::TypeError(
                crate::runtime::UNINIT_READ.to_string(),
            ));
        }
        Ok(&allocation.bytes[start..start + len])
    }

    /// End the value the `len` bytes at `address` hold: a move-out, or a
    /// declaration's fresh storage.
    pub(super) fn uninit(&mut self, address: u64, len: usize) -> Result<(), RuntimeError> {
        let start = self.writable(address, len)?;
        let allocation = self.allocation_mut(address)?;
        (start..start + len).for_each(|byte| allocation.set_init(byte, false));
        Ok(())
    }

    /// The kind and size of the live allocation whose base `address` is.
    pub(super) fn base(&self, address: u64) -> Result<(AllocationKind, usize), RuntimeError> {
        let allocation = self.allocation(address)?;
        if offset_of(address) != 0 || !allocation.live {
            return Err(RuntimeError::TypeError(
                if allocation.live {
                    "vm: free requires a live allocation-base pointer"
                } else {
                    "vm: double free of Pointer allocation"
                }
                .to_string(),
            ));
        }
        Ok((allocation.kind, allocation.bytes.len()))
    }

    /// The kind and size of the live allocation `address` points into.
    pub(super) fn extent(&self, address: u64) -> Result<(AllocationKind, usize), RuntimeError> {
        let allocation = self.allocation(address)?;
        if !allocation.live {
            return Err(RuntimeError::TypeError(
                "vm: use after Pointer deallocation".to_string(),
            ));
        }
        Ok((allocation.kind, allocation.bytes.len()))
    }

    /// The byte offset of `address`, whose `len` bytes a load may read.
    fn readable(&self, address: u64, len: usize) -> Result<(&Allocation, usize), RuntimeError> {
        let (allocation, start) = self.live(address, len)?;
        match allocation.kind {
            AllocationKind::Code => Err(RuntimeError::TypeError(
                "vm: read of a function's code".to_string(),
            )),
            _ => Ok((allocation, start)),
        }
    }

    /// The live allocation `address` points into, with `len` bytes in
    /// bounds from it, and the byte offset.
    fn live(&self, address: u64, len: usize) -> Result<(&Allocation, usize), RuntimeError> {
        let allocation = self.allocation(address)?;
        if !allocation.live {
            return Err(RuntimeError::TypeError(
                "vm: use after Pointer deallocation".to_string(),
            ));
        }
        let start = offset_of(address) as usize;
        if start
            .checked_add(len)
            .is_none_or(|end| end > allocation.bytes.len())
        {
            return Err(RuntimeError::TypeError(
                "vm: Pointer access out of bounds".to_string(),
            ));
        }
        Ok((allocation, start))
    }

    /// The byte offset of `address`, whose `len` bytes a store may write.
    fn writable(&self, address: u64, len: usize) -> Result<usize, RuntimeError> {
        let (allocation, start) = self.live(address, len)?;
        match allocation.kind {
            AllocationKind::Code | AllocationKind::Constant => Err(RuntimeError::TypeError(
                "vm: write to read-only storage".to_string(),
            )),
            AllocationKind::Stack | AllocationKind::Heap | AllocationKind::Comptime => Ok(start),
        }
    }

    fn allocation(&self, address: u64) -> Result<&Allocation, RuntimeError> {
        let index = allocation_index(address)?;
        self.allocations
            .get(index)
            .ok_or_else(|| RuntimeError::TypeError("vm: invalid Pointer provenance".to_string()))
    }

    fn allocation_mut(&mut self, address: u64) -> Result<&mut Allocation, RuntimeError> {
        let index = allocation_index(address)?;
        self.allocations
            .get_mut(index)
            .ok_or_else(|| RuntimeError::TypeError("vm: invalid Pointer provenance".to_string()))
    }
}

/// One allocation: its bytes, which of them hold a value, its kind, and
/// whether it is live. A freed allocation keeps its entry, so its id is
/// never reused.
struct Allocation {
    bytes: Vec<u8>,
    /// One bit per byte, set while the byte holds a value.
    init: Vec<u64>,
    kind: AllocationKind,
    live: bool,
}

impl Allocation {
    fn is_init(&self, byte: usize) -> bool {
        self.init[byte / 64] >> (byte % 64) & 1 == 1
    }

    fn set_init(&mut self, byte: usize, init: bool) {
        let word = &mut self.init[byte / 64];
        if init {
            *word |= 1 << (byte % 64);
        } else {
            *word &= !(1 << (byte % 64));
        }
    }
}

/// The byte offset an address holds, its low word.
pub(super) const fn offset_of(address: u64) -> u64 {
    address & 0xffff_ffff
}

/// The table index of the allocation `address` names: a null address names
/// none.
fn allocation_index(address: u64) -> Result<usize, RuntimeError> {
    match address >> 32 {
        0 => Err(RuntimeError::TypeError(
            "vm: dereference of dangling Pointer".to_string(),
        )),
        id => usize::try_from(id - 1)
            .map_err(|_| RuntimeError::TypeError("vm: invalid Pointer provenance".to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trap(result: Result<impl std::fmt::Debug, RuntimeError>) -> String {
        result.expect_err("traps").to_string()
    }

    /// The `len` bytes at `address`, `None` for a byte that holds no value.
    fn held(space: &AddressSpace, address: u64, len: usize) -> Vec<Option<u8>> {
        let allocation = space.allocation(address).unwrap();
        let start = offset_of(address) as usize;
        (start..start + len)
            .map(|byte| allocation.is_init(byte).then_some(allocation.bytes[byte]))
            .collect()
    }

    #[test]
    fn an_address_is_its_allocation_id_over_its_byte_offset() {
        let mut space = AddressSpace::default();
        let first = space.allocate(AllocationKind::Stack, 8, 8).unwrap();
        let second = space.allocate(AllocationKind::Stack, 4, 4).unwrap();
        assert_eq!(first, 1 << 32);
        assert_eq!(second, 2 << 32);
        space.write(second + 2, &[7, 9]).unwrap();
        assert_eq!(held(&space, second + 1, 3), vec![None, Some(7), Some(9)]);
    }

    #[test]
    fn a_freed_id_stays_dead_and_is_never_reused() {
        let mut space = AddressSpace::default();
        let base = space.allocate(AllocationKind::Stack, 4, 4).unwrap();
        space.free(base, AllocationKind::Stack).unwrap();
        assert!(trap(space.write(base, &[1])).contains("use after"));
        assert!(trap(space.free(base, AllocationKind::Stack)).contains("double free"));
        assert_eq!(
            space.allocate(AllocationKind::Stack, 4, 4).unwrap(),
            2 << 32
        );
    }

    #[test]
    fn a_typed_read_traps_on_a_byte_holding_no_value() {
        let mut space = AddressSpace::default();
        let base = space.allocate(AllocationKind::Heap, 4, 4).unwrap();
        space.write(base, &[1, 2]).unwrap();
        assert_eq!(space.read_init(base, 2).unwrap(), &[1, 2]);
        assert!(trap(space.read_init(base, 3)).contains("uninitialized"));
        let image = space.read_held(base, 4).unwrap();
        assert_eq!(image.bytes, [1, 2, 0, 0]);
        assert_eq!(image.init, [true, true, false, false]);
        space.uninit(base + 1, 1).unwrap();
        assert!(trap(space.read_init(base, 2)).contains("uninitialized"));
        let copy = space.allocate(AllocationKind::Stack, 4, 4).unwrap();
        space.write_held(copy, &image).unwrap();
        assert_eq!(held(&space, copy, 4), [Some(1), Some(2), None, None]);
    }

    #[test]
    fn null_out_of_bounds_and_read_only_accesses_trap() {
        let mut space = AddressSpace::default();
        let stack = space.allocate(AllocationKind::Stack, 2, 1).unwrap();
        let code = space.allocate(AllocationKind::Code, 0, 1).unwrap();
        assert!(trap(space.write(0, &[1])).contains("dangling"));
        assert!(trap(space.write(stack + 1, &[1, 2])).contains("out of bounds"));
        assert!(trap(space.write(code, &[])).contains("read-only"));
        assert!(trap(space.write(5 << 32, &[1])).contains("provenance"));
        assert!(trap(space.free(code, AllocationKind::Stack)).contains("allocation-base"));
    }
}
