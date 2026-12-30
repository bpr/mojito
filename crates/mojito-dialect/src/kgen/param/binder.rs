//! The identity of a compile-time parameter: the declaration that owns it and
//! its slot there, or a slot of a function type's own signature.

use std::borrow::Cow;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// The owner of a generator type's own binders, its signature slots
/// ([`ParamId::signature_slot`]).
///
/// Slot `i` of every signature is one identity, so where a type was spelled is
/// no part of it.
pub const CONTRACT_BINDER_OWNER: &str = "$contract";

/// The prefix of a `comptime for` binder's owner, which the loop's iterable
/// completes.
pub const COMPTIME_FOR_OWNER: &str = "$comptime_for@";

/// The owner spelling every [`ParamRef::unbound`] reference starts with.
pub const UNBOUND_BINDER_PREFIX: &str = "$unbound:";

/// The identity of a declared parameter.
///
/// It is the declaration that owns the binder and the slot within it. The
/// spelling is diagnostic metadata on
/// [`ParamRef`], never identity, so two declarations that both spell `n` have
/// different parameters and a `$` clone shares its template's. An overloaded
/// declaration is owned by its declaration-relative owner (`tally@decl1`,
/// `mojito_symbol::symbol::declaration_owner`), never by the symbol it
/// lowers to, so two overloads of one name never share a binder.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ParamId {
    pub owner: Arc<str>,
    pub slot: usize,
}

impl ParamId {
    pub fn new(owner: &str, slot: usize) -> Self {
        Self {
            owner: Arc::from(owner),
            slot,
        }
    }

    /// The slot `index` of the function type `depth` signatures out from a
    /// reference to it, upstream's `#kgen.param.index.ref<depth, index>`.
    ///
    /// A function type declares its parameters as the slots of depth 0, so
    /// two types spelled alike are one type wherever they are written, and a
    /// type within it names one of them a depth further out for each
    /// signature between.
    pub fn signature_slot(depth: u32, index: usize) -> Self {
        Self::new(&signature_owner(depth), index)
    }

    /// The depth of the signature slot this is ([`Self::signature_slot`]),
    /// or `None` for a parameter a declaration names.
    pub fn signature_depth(&self) -> Option<u32> {
        signature_depth(&self.owner)
    }

    /// This parameter as it is named outside the `signatures` innermost
    /// signatures around the reference: a slot that many signatures nearer,
    /// `None` for a slot one of them declares, and a named parameter as it
    /// is.
    pub fn outside(&self, signatures: u32) -> Option<Self> {
        match self.signature_depth() {
            None => Some(self.clone()),
            Some(depth) => Some(Self::signature_slot(
                depth.checked_sub(signatures)?,
                self.slot,
            )),
        }
    }

    /// This parameter as a reference `signatures` further signatures in names
    /// it, the inverse of [`Self::outside`].
    #[must_use]
    pub fn inside(&self, signatures: u32) -> Self {
        (self.signature_depth()).map_or_else(
            || self.clone(),
            |depth| Self::signature_slot(depth + signatures, self.slot),
        )
    }
}

impl serde::Serialize for ParamId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        (&*self.owner, self.slot).serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for ParamId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let (owner, slot) = <(String, usize)>::deserialize(deserializer)?;
        Ok(Self::new(&owner, slot))
    }
}

/// A reference to a declared parameter, with its source spelling attached.
///
/// The identity alone decides equality, so a reference shows the name it was
/// built with.
#[derive(Debug, Clone)]
pub struct ParamRef {
    pub id: ParamId,
    pub name: Arc<str>,
}

impl ParamRef {
    /// A reference no declaration in scope binds, identified by its spelling
    /// alone. It equals only another unbound reference of the same spelling
    /// and is bound by no environment.
    pub fn unbound(name: &str) -> Self {
        Self {
            id: ParamId::new(&format!("{UNBOUND_BINDER_PREFIX}{name}"), 0),
            name: Arc::from(name),
        }
    }

    pub fn is_unbound(&self) -> bool {
        self.id.owner.starts_with(UNBOUND_BINDER_PREFIX)
    }
}

impl serde::Serialize for ParamRef {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        (&self.id, &*self.name).serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for ParamRef {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let (id, name) = <(ParamId, String)>::deserialize(deserializer)?;
        Ok(Self {
            id,
            name: Arc::from(name),
        })
    }
}

impl PartialEq for ParamRef {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for ParamRef {}

impl fmt::Display for ParamRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

impl Hash for ParamRef {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

/// The owner of the slots of the signature `depth` signatures out
/// ([`ParamId::signature_slot`]).
pub fn signature_owner(depth: u32) -> Cow<'static, str> {
    match depth {
        0 => Cow::Borrowed(CONTRACT_BINDER_OWNER),
        depth => Cow::Owned(format!("{CONTRACT_BINDER_OWNER}^{depth}")),
    }
}

/// The depth of the signature slots `owner` owns ([`signature_owner`]), or
/// `None` for a declaration.
pub fn signature_depth(owner: &str) -> Option<u32> {
    match owner.strip_prefix(CONTRACT_BINDER_OWNER)? {
        "" => Some(0),
        depth => depth.strip_prefix('^')?.parse().ok(),
    }
}
