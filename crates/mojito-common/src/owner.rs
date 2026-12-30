//! The identity of a value binding, which the check gives and every later
//! phase names the binding by.

use std::cell::Cell;

/// Stable identity of a value binding in one checker run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OwnerId(pub u32);

/// An owner is one check's numbering, so no encoding carries one outside
/// [`encoding_packaged_owners`]: writing a value that holds one fails,
/// naming why.
impl serde::Serialize for OwnerId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if OWNERS_ENCODE.get() {
            return serializer.serialize_u32(self.0);
        }
        Err(serde::ser::Error::custom(format!(
            "binding owner {} is local to one check",
            self.0
        )))
    }
}

impl<'de> serde::Deserialize<'de> for OwnerId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        if OWNERS_ENCODE.get() {
            return u32::deserialize(deserializer).map(Self);
        }
        Err(serde::de::Error::custom(
            "a binding owner is local to one check",
        ))
    }
}

/// Run `f` with [`OwnerId`]'s encoding permitted: inside it an owner
/// encodes and decodes as its bare number.
///
/// A package's bodies carry the package build's binding owners in their types
/// verbatim, spelled `$v<n>`; only the package's body records are written and
/// read under this permit, and the Pliron dialect census
/// (`examples/dialect_census.rs`) encodes under it to compare a round-tripped
/// type's bytes with the original's.
pub fn encoding_packaged_owners<R>(f: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            OWNERS_ENCODE.set(self.0);
        }
    }
    let _restore = Restore(OWNERS_ENCODE.replace(true));
    f()
}

thread_local! {
    static OWNERS_ENCODE: Cell<bool> = const { Cell::new(false) };
}
