//! Symbol references: the names of a program's symbols, a function or a
//! struct, after MLIR's `SymbolRefAttr`.
//!
//! Every field of a MIR body, type, or value that refers to a symbol holds
//! it as a [`SymbolRef`]: a struct type, a frozen struct value, a
//! compile-time application, a callee, a selected method or operator, a
//! subscript or iterator target, a closure's function, a function
//! constant, a lifecycle member, and a checked default's evaluator or
//! conversion. It encodes as a newtype every encoding Mojito uses passes
//! through, so a package's bytes are those of the bare string. A walk over a value's encoding (`mir::SymbolTable`) tells a
//! reference from a local, field, or literal spelling by the newtype's name,
//! as MLIR's `getSymbolUses` visits only `SymbolRefAttr`s.

use mojito_ast::lang_items::LangItem;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// The newtype name a symbol reference encodes under.
pub const SYMBOL_REF: &str = "SymbolRef";

/// A reference to a program symbol, by its name.
///
/// Reading one as a string is implicit; making one from a string is not, so
/// a name becomes a reference only where [`SymbolRef::new`] says it does.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SymbolRef(String);

impl SymbolRef {
    /// The reference to the symbol `name`.
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    /// The symbol's name.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The symbol's name, as an owned string.
    pub fn into_string(self) -> String {
        self.0
    }
}

/// A reference hashes and compares as its name, so a table keyed by
/// references is searched by a name.
/// A lang item's linked identity.
impl From<LangItem> for SymbolRef {
    fn from(item: LangItem) -> Self {
        Self::new(item.linked())
    }
}

impl std::borrow::Borrow<str> for SymbolRef {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl std::ops::Deref for SymbolRef {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl PartialEq<str> for SymbolRef {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for SymbolRef {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl PartialEq<String> for SymbolRef {
    fn eq(&self, other: &String) -> bool {
        self.0 == *other
    }
}

impl PartialEq<SymbolRef> for str {
    fn eq(&self, other: &SymbolRef) -> bool {
        self == other.0
    }
}

impl PartialEq<SymbolRef> for &str {
    fn eq(&self, other: &SymbolRef) -> bool {
        *self == other.0
    }
}

impl PartialEq<SymbolRef> for String {
    fn eq(&self, other: &SymbolRef) -> bool {
        *self == other.0
    }
}

impl fmt::Display for SymbolRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

/// The name, quoted, as a string's.
impl fmt::Debug for SymbolRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl Serialize for SymbolRef {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Tagged(&self.0).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SymbolRef {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self)
    }
}

/// The struct whose member `member` (`__init__`) the function symbol
/// `symbol` names.
///
/// It is the spelling before `.member`, which ends the symbol or precedes a
/// `$`-mangled overload or specialization suffix (`E2.__init__$ov$Int$Int`
/// is `E2`'s); `None` for any other symbol. A suffix is sanitized, so one
/// holding a `.` names a member of a body nested in that member instead
/// (`S.__init__$g$__storage.__deinit__`, the destructor of a closure an
/// initializer declares), which is no member `member` of `S`.
/// `mojito_symbol::symbol::lifecycle_constructor` reads a constructor's
/// struct through it, and a parameter expression displays an `__init__`
/// application under it.
pub fn member_owner<'s>(symbol: &'s str, member: &str) -> Option<&'s str> {
    let (owner, rest) = symbol.rsplit_once(&format!(".{member}"))?;
    (rest.is_empty() || rest.starts_with('$') && !rest.contains('.')).then_some(owner)
}

/// The symbol name `0`, encoded as the newtype [`SYMBOL_REF`].
struct Tagged<'a>(&'a str);

impl Serialize for Tagged<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_struct(SYMBOL_REF, self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_member_of_a_nested_body_has_no_member_owner() {
        assert_eq!(
            member_owner("E2.__init__$ov$Int$Int", "__init__"),
            Some("E2")
        );
        assert_eq!(
            member_owner("S.__init__$g$__storage.__deinit__", "__init__"),
            None
        );
    }

    #[test]
    fn a_reference_encodes_as_its_bare_name() {
        let bytes = postcard::to_stdvec(&SymbolRef::new("Box")).unwrap();
        assert_eq!(bytes, postcard::to_stdvec("Box").unwrap());
        assert_eq!(
            postcard::from_bytes::<SymbolRef>(&bytes).unwrap(),
            SymbolRef::new("Box")
        );
    }
}
