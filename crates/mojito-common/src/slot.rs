//! A function's slots, named by number: what the HIR allocates, the emitter
//! declares, and the dialects' ownership rules follow.

/// A slot of a function's frame, by its index in slot order.
pub type VarId = u32;

/// The tag a slot's name carries after its binding's spelling when a slot of
/// the frame already has that spelling (`x$shadow3`).
pub const SHADOW_SLOT_TAG: &str = "$shadow";
