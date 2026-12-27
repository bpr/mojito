//! The vocabulary of a native layout: a size and an alignment, and the C-style
//! rules that compose them into an aggregate.
//!
//! What a type's layout is, its dialect type answers
//! (`mojito_dialect::layout`). The runtime contract's descriptors compose here.

/// Size and alignment in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub size: u64,
    pub align: u64,
}

impl Layout {
    pub const fn new(size: u64, align: u64) -> Self {
        Self { size, align }
    }

    /// The layout of a zero-sized type.
    pub const ZERO: Self = Self::new(0, 1);
}

/// An aggregate layout with the byte offset of every field, in declaration
/// order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructLayout {
    pub layout: Layout,
    pub offsets: Vec<u64>,
}

/// Compose already-computed field layouts into a C-style aggregate: each field
/// at the next offset aligned for it, total size padded to the aggregate
/// alignment (the max field alignment, at least 1).
pub fn compose(fields: &[Layout]) -> StructLayout {
    let mut offset = 0u64;
    let mut align = 1u64;
    let mut offsets = Vec::with_capacity(fields.len());
    for field in fields {
        offset = align_up(offset, field.align);
        offsets.push(offset);
        offset += field.size;
        align = align.max(field.align);
    }
    StructLayout {
        layout: Layout::new(align_up(offset, align), align),
        offsets,
    }
}

/// `offset` rounded up to a multiple of `align`.
pub const fn align_up(offset: u64, align: u64) -> u64 {
    debug_assert!(align.is_power_of_two());
    offset.div_ceil(align) * align
}
