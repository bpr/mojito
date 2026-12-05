//! A frame's register block: the bytes each register holds at its loaded
//! offset, with an init mask saying which of them hold a value, so an
//! aggregate copied through a register keeps the bytes it holds no value
//! in (`docs/vm-memory-plan.md`, "The target invariant").
//!
//! The mask starts set. Only an op whose result may hold no value in some
//! byte writes it: an aggregate's construction, extraction, copy, or
//! load, a transfer, a call's result, and `#interp.uninitmem`. Every other
//! op defines a register whose every byte holds a value, and a register
//! has one defining op, so its mask stays set.

use super::load::Slot;
use super::memory::Held;
use std::ops::{Index, IndexMut, Range};

/// A frame's register block.
pub(super) struct Block {
    bytes: Vec<u8>,
    init: Vec<bool>,
}

impl Block {
    /// A block of `size` bytes, each holding a value.
    pub(super) fn new(size: usize) -> Self {
        Self {
            bytes: vec![0; size],
            init: vec![true; size],
        }
    }

    /// The bytes and mask register `slot` holds.
    pub(super) fn held(&self, slot: Slot) -> Held {
        Held {
            bytes: self.bytes[slot.range()].to_vec(),
            init: self.init[slot.range()].to_vec(),
        }
    }

    /// Whether every byte of `slot` holds a value.
    pub(super) fn holds(&self, slot: Slot) -> bool {
        self.init[slot.range()].iter().all(|init| *init)
    }

    /// Write `held` at byte `offset`.
    pub(super) fn put_at(&mut self, offset: usize, held: &Held) {
        let range = offset..offset + held.bytes.len();
        self.bytes[range.clone()].copy_from_slice(&held.bytes);
        self.init[range].copy_from_slice(&held.init);
    }

    /// Write `bytes` at byte `offset`, each holding a value.
    pub(super) fn write_at(&mut self, offset: usize, bytes: &[u8]) {
        let range = offset..offset + bytes.len();
        self.bytes[range.clone()].copy_from_slice(bytes);
        self.init[range].fill(true);
    }

    /// Copy `src`'s bytes and mask to byte `offset`.
    pub(super) fn copy_to(&mut self, src: Slot, offset: usize) {
        self.bytes.copy_within(src.range(), offset);
        self.init.copy_within(src.range(), offset);
    }

    /// `slot` holds no value in any byte.
    pub(super) fn uninit(&mut self, slot: Slot) {
        self.bytes[slot.range()].fill(0);
        self.init[slot.range()].fill(false);
    }
}

impl Index<usize> for Block {
    type Output = u8;

    fn index(&self, byte: usize) -> &u8 {
        &self.bytes[byte]
    }
}

impl Index<Range<usize>> for Block {
    type Output = [u8];

    fn index(&self, range: Range<usize>) -> &[u8] {
        &self.bytes[range]
    }
}

/// A write of a register's bytes by a lane or address op, whose every
/// byte holds a value.
impl IndexMut<Range<usize>> for Block {
    fn index_mut(&mut self, range: Range<usize>) -> &mut [u8] {
        &mut self.bytes[range]
    }
}
