//! The interim carrier of a MIR type into Pliron, `mojito.mir_ty`.
//!
//! [`crate::types`] gives every other `TyKind` its upstream-named type;
//! this one Pliron type still stands for the five that have none yet:
//! MLIR's builtin `index` (`TyKind::Index`), which Pliron's builtin
//! dialect lacks, and the callable kinds (`Func`, `GenericFunc`,
//! `Generator`, `Overload`), whose parameter declarations and signature
//! metadata have no attributes yet. It holds an [`Encoded`] value, the
//! postcard bytes the origin leaves hold too.
//!
//! Identity is the bytes, not `Ty`'s equality, which leaves decorations out
//! (`Ty::carries_decorations`): two types equal by `Ty` but decorated apart
//! are two Pliron types, as the MIR text round trip needs.

use core::fmt::{self, Write as _};
use core::hash::{Hash, Hasher};
use core::marker::PhantomData;

use pliron::context::Context;
use pliron::derive::{CloneIntoContext, CloneTypeIntoContext, StableHash, pliron_type};
use pliron::input_error;
use pliron::irbuild::decontext::{CloneIntoContext, StableHash};
use pliron::parsable::{IntoParseResult, Parsable, ParseResult, StateStream, StreamLocation};
use pliron::printable::{self, Printable};
use pliron::result::Result;
use pliron::r#type::{TypeHandle, TypedHandle};
use pliron::{arg_error_noloc, input_err_noloc, input_error_noloc};
use serde::Serialize;
use serde::de::DeserializeOwned;

use mojito_types::origin::encoding_packaged_owners;
use mojito_types::types::Ty;

/// A value held as its postcard bytes: printed as a quoted lowercase hex
/// string, validated when parsed, and decoded on demand.
pub struct Encoded<T> {
    bytes: Vec<u8>,
    _value: PhantomData<fn() -> T>,
}

impl<T: Serialize + DeserializeOwned> Encoded<T> {
    /// `value`'s encoding. A binding owner is one check's numbering, as in
    /// MIR text (`$v<n>`), so it is carried verbatim: the carrier holds one
    /// compilation's MIR. A value holding a process-local part (a parameter
    /// hole) has no encoding, and is refused by name.
    pub fn new(value: &T) -> Result<Self> {
        encoding_packaged_owners(|| postcard::to_stdvec(value))
            .map(Self::from_bytes)
            .map_err(|error| arg_error_noloc!("no encoding carries this value: {error}"))
    }

    /// The value the bytes encode.
    pub fn decode(&self) -> Result<T> {
        encoding_packaged_owners(|| postcard::from_bytes(&self.bytes))
            .map_err(|error| input_error_noloc!("malformed encoded value: {error}"))
    }

    /// The encoding `text` spells, validated by decoding it.
    fn from_hex(text: &str) -> Result<Self> {
        let digits = text.as_bytes();
        if !digits.len().is_multiple_of(2) {
            return input_err_noloc!("an encoded value has an odd number of hex digits");
        }
        let bytes = digits
            .chunks(2)
            .map(|pair| Some(hex_digit(pair[0])? << 4 | hex_digit(pair[1])?))
            .collect::<Option<Vec<u8>>>();
        let Some(bytes) = bytes else {
            return input_err_noloc!("an encoded value is not lowercase hex: `{text}`");
        };
        let encoded = Self::from_bytes(bytes);
        encoded.decode()?;
        Ok(encoded)
    }

    const fn from_bytes(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            _value: PhantomData,
        }
    }
}

impl<T> Clone for Encoded<T> {
    fn clone(&self) -> Self {
        Self {
            bytes: self.bytes.clone(),
            _value: PhantomData,
        }
    }
}

impl<T> PartialEq for Encoded<T> {
    fn eq(&self, other: &Self) -> bool {
        self.bytes == other.bytes
    }
}

impl<T> Eq for Encoded<T> {}

impl<T> Hash for Encoded<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.bytes.hash(state);
    }
}

impl<T> fmt::Debug for Encoded<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Encoded({} bytes)", self.bytes.len())
    }
}

impl<T> Printable for Encoded<T> {
    fn fmt(
        &self,
        ctx: &Context,
        state: &printable::State,
        f: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        let hex = self.bytes.iter().fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        });
        hex.fmt(ctx, state, f)
    }
}

impl<T: Serialize + DeserializeOwned> Parsable for Encoded<T> {
    type Arg = ();
    type Parsed = Self;

    fn parse<'a>(state_stream: &mut StateStream<'a>, (): Self::Arg) -> ParseResult<'a, Self> {
        let loc = state_stream.loc();
        let (text, _) = String::parse(state_stream, ())?;
        Self::from_hex(&text)
            .map_err(|error| input_error!(loc, "{}", error.err))
            .into_parse_result()
    }
}

/// The bytes are context-free, so they hash and clone as they are.
impl<T> StableHash for Encoded<T> {
    fn stable_hash(&self, _: &Context, mut state: &mut dyn Hasher) {
        "mojito.encoded".hash(&mut state);
        self.bytes.hash(&mut state);
    }
}

impl<T> CloneIntoContext for Encoded<T> {
    fn clone_into_context(&self, _: &Context, _: &mut Context) -> Result<Self> {
        Ok(self.clone())
    }
}

/// A MIR type of the five kinds with no upstream-named type yet, as its
/// encoding.
#[pliron_type(
    name = "mojito.mir_ty",
    format = "`<` $0 `>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct MirTyType(pub Encoded<Ty>);

impl MirTyType {
    /// The Pliron type standing for `ty` in `ctx`.
    pub fn handle(ctx: &Context, ty: &Ty) -> Result<TypeHandle> {
        Ok(Self::get(ctx, Encoded::new(ty)?).to_handle())
    }

    /// The MIR type `handle` stands for; any other Pliron type is refused.
    pub fn ty(ctx: &Context, handle: TypeHandle) -> Result<Ty> {
        TypedHandle::<Self>::from_handle(handle, ctx)?
            .deref(ctx)
            .0
            .decode()
    }
}

const fn hex_digit(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
