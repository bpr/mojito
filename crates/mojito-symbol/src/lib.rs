//! Callable identity: the signature-qualified overload symbol scheme, specialization
//! mangling, and symbol resolution helpers. The single owner of lowered
//! symbol spelling (see `docs/symbol-map.md`), whose types' keys `type_key`
//! spells from either form the compiler holds a type in.

pub mod symbol;
pub mod symbol_ref;
pub mod type_key;
