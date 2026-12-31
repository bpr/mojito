//! The dialects' bytecode: how a package holds a type or an attribute, after
//! MLIR's `BytecodeDialectInterface`.
//!
//! MLIR bytecode holds each type and attribute once per file, in one section,
//! and each dialect's interface writes and reads the entries of its own. Its
//! reader parses an entry into the context the first time something names it.
//! A package does the same. Each dialect lists the fields of its types and
//! attributes once, for both directions (`kgen::bytecode` and its siblings),
//! as upstream's `KGENDialectBytecode.td` and `LITDialectBytecode.td` do.
//!
//! An entry starts with its dialect and a code for its class there, a type's
//! below [`ATTRIBUTE_CODES`] and an attribute's from it. A type or an
//! attribute an entry holds is the index of an earlier entry, so reading one
//! never comes back to itself. A record refers to a type by its index too.
//!
//! A read section ([`Section`]) belongs to its package and is shared by every
//! compile. What its entries were read as belongs to one context, whose table
//! [`Section::attach`] opens.
//!
//! Pliron 0.20.0 has no bytecode of its own. This is Mojito's until a release
//! carries one (`docs/pliron-future.md`).

mod entry_table;

use std::any::{Any, TypeId};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Range;
use std::sync::Arc;

use pliron::attribute::Attribute;
use pliron::builtin::attributes::IntegerAttr;
use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::{FunctionType, IntegerType, Signedness};
use pliron::context::Context;
use pliron::r#type::TypedHandle;
use pliron::r#type::{Type, TypeHandle};
use pliron::uniqued_any::Uniqued;
use pliron::utils::apint::{APInt, bw};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::kgen::param::ParamKey;
use crate::package_declarations::LibraryRoot;
use crate::types::{PayloadAddressSpace, PayloadDtype, PayloadTyArg};
use entry_table::EntryTable;

/// The first code of a dialect's attributes; the codes below it are its
/// types'.
pub const ATTRIBUTE_CODES: u8 = 0x80;

/// A value a package holds as the dialects hold it.
pub trait Bytecode: Sized {
    /// Write the value at the end of `writer`'s bytes.
    ///
    /// # Errors
    ///
    /// A type no dialect lists, or a file outside the library's root.
    fn write(&self, writer: &mut Writer<'_>) -> Result<(), String>;

    /// Read a value from the start of `reader`'s bytes.
    ///
    /// # Errors
    ///
    /// Bytes [`Self::write`] did not write.
    fn read(reader: &mut Reader<'_>) -> Result<Self, String>;
}

/// An attribute a section holds once: the storage of a uniqued key.
pub trait AttributeEntry: Bytecode + Any + Hash + Eq + Send {
    /// The dialect it is of.
    const DIALECT: &'static str;
    /// Its code there, at least [`ATTRIBUTE_CODES`].
    const CODE: u8;
}

/// The section of a package being written, from one context.
///
/// Each type and attribute its records hold is written once.
#[derive(Default)]
pub struct SectionWriter {
    /// The library whose files the package names relative to its root.
    root: Option<LibraryRoot>,
    /// Each entry's bytes, in index order.
    entries: Vec<Vec<u8>>,
    /// The index of each type written so far.
    types: HashMap<TypeHandle, u32>,
    /// The index of each parameter expression written so far.
    expressions: HashMap<ParamKey, u32>,
    /// The index of each other attribute written so far: for each class `T`, a
    /// `HashMap<Uniqued<T>, u32>`.
    attributes: HashMap<TypeId, Box<dyn Any>>,
}

impl SectionWriter {
    /// An empty section, whose files are named relative to `root` when there
    /// is one.
    pub fn new(root: Option<&LibraryRoot>) -> Self {
        Self {
            root: root.cloned(),
            ..Self::default()
        }
    }

    /// `value` as a record's bytes, each type and attribute it holds an entry
    /// of the section.
    ///
    /// # Errors
    ///
    /// As [`Bytecode::write`].
    pub fn record(&mut self, ctx: &Context, value: &impl Bytecode) -> Result<Vec<u8>, String> {
        self.bytes(ctx, |writer| value.write(writer))
    }

    /// The index of the entry `ty` is, written first when it is new.
    ///
    /// # Errors
    ///
    /// As [`Bytecode::write`].
    pub fn type_index(&mut self, ctx: &Context, ty: TypeHandle) -> Result<u32, String> {
        if let Some(index) = self.types.get(&ty) {
            return Ok(*index);
        }
        let entry = self.bytes(ctx, |writer| write_type(ty, writer))?;
        let index = self.push(entry);
        self.types.insert(ty, index);
        Ok(index)
    }

    /// The index of the entry the expression `key` is, written first when it
    /// is new.
    fn expression_index(&mut self, ctx: &Context, key: ParamKey) -> Result<u32, String> {
        if let Some(index) = self.expressions.get(&key) {
            return Ok(*index);
        }
        let entry = self.bytes(ctx, |writer| write_expression(key, writer))?;
        let index = self.push(entry);
        self.expressions.insert(key, index);
        Ok(index)
    }

    /// The section's bytes, which [`Section::new`] reads.
    pub fn finish(self) -> Vec<u8> {
        EntryTable::encode(&self.entries)
    }

    /// The index of the entry `key` is, written first when it is new.
    fn attribute_index<T: AttributeEntry>(
        &mut self,
        ctx: &Context,
        key: Uniqued<T>,
    ) -> Result<u32, String> {
        let written = self
            .attributes
            .get(&TypeId::of::<T>())
            .and_then(|written| written.downcast_ref::<HashMap<Uniqued<T>, u32>>())
            .and_then(|written| written.get(&key));
        if let Some(index) = written {
            return Ok(*index);
        }
        let entry = self.bytes(ctx, |writer| {
            writer.code(dialect_position(T::DIALECT)?);
            writer.code(T::CODE);
            key.get(ctx).write(writer)
        })?;
        let index = self.push(entry);
        if let Some(written) = self
            .attributes
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(HashMap::<Uniqued<T>, u32>::new()))
            .downcast_mut::<HashMap<Uniqued<T>, u32>>()
        {
            written.insert(key, index);
        }
        Ok(index)
    }

    /// The bytes `write` writes.
    fn bytes(
        &mut self,
        ctx: &Context,
        write: impl FnOnce(&mut Writer<'_>) -> Result<(), String>,
    ) -> Result<Vec<u8>, String> {
        let mut writer = Writer {
            ctx,
            section: self,
            bytes: Vec::new(),
        };
        write(&mut writer)?;
        Ok(writer.bytes)
    }

    fn push(&mut self, entry: Vec<u8>) -> u32 {
        let index = self.entries.len() as u32;
        self.entries.push(entry);
        index
    }
}

/// Where a value's bytes go: a record's, or one entry's.
pub struct Writer<'w> {
    ctx: &'w Context,
    section: &'w mut SectionWriter,
    bytes: Vec<u8>,
}

impl<'w> Writer<'w> {
    /// The context the values are of.
    pub const fn context(&self) -> &'w Context {
        self.ctx
    }

    /// Write a class's or a case's code.
    pub fn code(&mut self, code: u8) {
        self.bytes.push(code);
    }

    /// Write the source file `file`, relative to the library's root when the
    /// section has one. A location of no file names the empty one.
    ///
    /// # Errors
    ///
    /// A file outside the root.
    pub fn file(&mut self, file: &str) -> Result<(), String> {
        match &self.section.root {
            Some(root) if !file.is_empty() => root.relative(file)?.write(self),
            _ => file.to_string().write(self),
        }
    }

    /// Write a value by the encoding its Rust form derives.
    ///
    /// # Errors
    ///
    /// A value that does not encode.
    pub fn derived(&mut self, value: &impl Serialize) -> Result<(), String> {
        let bytes = postcard::to_stdvec(value).map_err(|error| error.to_string())?;
        self.bytes.extend_from_slice(&bytes);
        Ok(())
    }
}

/// The section of a package that holds each type and attribute its records
/// name, its entries read in place.
pub struct Section {
    entries: EntryTable,
    /// The library root its files are read under, when it names any relative
    /// to one.
    root: Option<LibraryRoot>,
}

impl Section {
    /// The section at `range` of `bytes`, its files under `root` when it
    /// names them relative to one.
    ///
    /// # Errors
    ///
    /// When the range leaves `bytes`, or its offset table is malformed.
    pub fn new(
        bytes: Arc<dyn AsRef<[u8]> + Send + Sync>,
        range: Range<usize>,
        root: Option<&LibraryRoot>,
    ) -> Result<Self, String> {
        Ok(Self {
            entries: EntryTable::new(bytes, range)?,
            root: root.cloned(),
        })
    }

    /// Open the table of what `ctx` has read of the section, unless it is
    /// open.
    pub fn attach(self: &Arc<Self>, ctx: &mut Context) {
        if self.table(ctx).is_some() {
            return;
        }
        let index = if let Some(&index) = ctx.aux_data_map.get(&AUX_KEY_ATTACHED_SECTIONS) {
            index
        } else {
            let index = ctx.aux_data.insert(Box::new(AttachedSections::default()));
            ctx.aux_data_map
                .insert(AUX_KEY_ATTACHED_SECTIONS.clone(), index);
            index
        };
        if let Some(AttachedSections(tables)) = ctx.aux_data[index].downcast_mut() {
            tables.push(Table {
                section: Arc::clone(self),
                nodes: (0..self.entries.len()).map(|_| OnceCell::new()).collect(),
            });
        }
    }

    /// The value the record `bytes` holds, its types and attributes nodes of
    /// `ctx`.
    ///
    /// # Errors
    ///
    /// When `ctx` has no table of the section, or the bytes are no record of
    /// a `T`.
    pub fn record<T: Bytecode>(self: &Arc<Self>, ctx: &Context, bytes: &[u8]) -> Result<T, String> {
        // Any entry is earlier than a record.
        read_whole(ctx, self.attached(ctx)?, bytes, u32::MAX, T::read)
    }

    /// The type at `index`, read into `ctx` the first time it is asked for.
    ///
    /// # Errors
    ///
    /// When `ctx` has no table of the section, or the entry is no type.
    pub fn type_at(self: &Arc<Self>, ctx: &Context, index: u32) -> Result<TypeHandle, String> {
        self.attached(ctx)?.type_at(ctx, index)
    }

    /// How many entries the section holds.
    pub const fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the section holds no entry.
    pub const fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// How many entries `ctx` has read.
    pub fn read_into(self: &Arc<Self>, ctx: &Context) -> usize {
        self.table(ctx).map_or(0, |table| {
            let read = table.nodes.iter().filter(|node| node.get().is_some());
            read.count()
        })
    }

    fn table<'c>(self: &Arc<Self>, ctx: &'c Context) -> Option<&'c Table> {
        let index = ctx.aux_data_map.get(&AUX_KEY_ATTACHED_SECTIONS)?;
        let AttachedSections(tables) = ctx.aux_data[*index].downcast_ref()?;
        tables
            .iter()
            .find(|table| Arc::ptr_eq(&table.section, self))
    }

    fn attached<'c>(self: &Arc<Self>, ctx: &'c Context) -> Result<&'c Table, String> {
        self.table(ctx)
            .ok_or_else(|| "the context has not loaded the type section's package".to_string())
    }
}

impl std::fmt::Debug for Section {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Section")
            .field("entries", &self.len())
            .finish_non_exhaustive()
    }
}

/// Where a value's bytes come from: a record's, or one entry's.
pub struct Reader<'r> {
    ctx: &'r Context,
    table: &'r Table,
    bytes: &'r [u8],
    /// The entry's index, which every entry it names is below.
    index: u32,
}

impl<'r> Reader<'r> {
    /// The context the values are read into.
    pub const fn context(&self) -> &'r Context {
        self.ctx
    }

    /// Read a class's or a case's code.
    ///
    /// # Errors
    ///
    /// No byte is left.
    pub fn code(&mut self) -> Result<u8, String> {
        let [code] = self.take()?;
        Ok(code)
    }

    /// Read a source file [`Writer::file`] wrote, under the root the section
    /// is read under.
    ///
    /// # Errors
    ///
    /// Bytes that are no string.
    pub fn file(&mut self) -> Result<String, String> {
        let file = String::read(self)?;
        Ok(match &self.table.section.root {
            Some(root) if !file.is_empty() => root.join(&file),
            _ => file,
        })
    }

    /// Read a value [`Writer::derived`] wrote.
    ///
    /// # Errors
    ///
    /// Bytes that do not decode.
    pub fn derived<T: DeserializeOwned>(&mut self) -> Result<T, String> {
        let (value, rest) =
            postcard::take_from_bytes(self.bytes).map_err(|error| error.to_string())?;
        self.bytes = rest;
        Ok(value)
    }

    /// The next `N` bytes.
    fn take<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let (taken, rest) = self.bytes.split_first_chunk().ok_or_else(truncated)?;
        self.bytes = rest;
        Ok(*taken)
    }

    /// The index of an entry earlier than the one being read.
    fn child(&mut self) -> Result<u32, String> {
        let child = u32::read(self)?;
        if child >= self.index {
            return Err(format!("it names entry {child}, which is not before it"));
        }
        Ok(child)
    }
}

/// Run `encode` with each type a derived encoding holds written to `section`,
/// from `ctx`: [`encoded_type`] answers inside it.
///
/// The check's records derive their encodings, which take no context.
pub fn encoding<R>(ctx: &Context, section: &mut SectionWriter, encode: impl FnOnce() -> R) -> R {
    let writing = RefCell::new(std::mem::take(section));
    let result = CONTEXT.set(ctx, || WRITING.set(&writing, encode));
    *section = writing.into_inner();
    result
}

/// Run `decode` with each type a derived encoding holds read from `section`
/// into `ctx`: [`decoded_type`] answers inside it.
pub fn decoding<R>(ctx: &Context, section: &Arc<Section>, decode: impl FnOnce() -> R) -> R {
    CONTEXT.set(ctx, || READING.set(section, decode))
}

/// The index `ty` encodes as inside [`encoding`].
///
/// # Errors
///
/// Outside it, or as [`Bytecode::write`].
pub fn encoded_type(ty: TypeHandle) -> Result<u32, String> {
    if !WRITING.is_set() {
        return Err("a type encodes in a package's records alone".to_string());
    }
    CONTEXT.with(|ctx| WRITING.with(|section| section.borrow_mut().type_index(ctx, ty)))
}

/// The type that encoded as `index`, inside [`decoding`].
///
/// # Errors
///
/// Outside it, or as [`Section::type_at`].
pub fn decoded_type(index: u32) -> Result<TypeHandle, String> {
    if !READING.is_set() {
        return Err("a type decodes from a package's records alone".to_string());
    }
    CONTEXT.with(|ctx| READING.with(|section| section.type_at(ctx, index)))
}

/// The derived encoding of a value of the dialects': the bytes of a record.
///
/// It is written inside [`encoding`] and read inside [`decoding`] alone, its
/// types and attributes in the context the records decode in.
///
/// A field of one names it, `#[serde(with = "mojito_dialect::bytecode::recorded")]`.
pub mod recorded {
    use super::{Bytecode, CONTEXT, READING, WRITING};
    use serde::{Deserialize, Serialize};

    pub fn serialize<T: Bytecode, S: serde::Serializer>(
        value: &T,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        if !WRITING.is_set() {
            return Err(serde::ser::Error::custom(
                "a value of the dialects' encodes in a package's records alone",
            ));
        }
        CONTEXT
            .with(|ctx| WRITING.with(|section| section.borrow_mut().record(ctx, value)))
            .map_err(serde::ser::Error::custom)?
            .serialize(serializer)
    }

    pub fn deserialize<'de, T: Bytecode, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<T, D::Error> {
        let bytes = Vec::<u8>::deserialize(deserializer)?;
        if !READING.is_set() {
            return Err(serde::de::Error::custom(
                "a value of the dialects' decodes from a package's records alone",
            ));
        }
        CONTEXT
            .with(|ctx| READING.with(|section| section.record(ctx, &bytes)))
            .map_err(serde::de::Error::custom)
    }
}

/// A type argument encodes as a record of the section ([`recorded`]).
impl Serialize for PayloadTyArg {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        recorded::serialize(self, serializer)
    }
}

/// The argument of a record of the section ([`recorded`]).
impl<'de> Deserialize<'de> for PayloadTyArg {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        recorded::deserialize(deserializer)
    }
}

/// A struct's fields, or an enum's cases under their codes, each written and
/// read in the order listed.
///
/// A field or a case left out does not compile. `path` marks a string that
/// names a source file ([`Writer::file`]).
macro_rules! bytecode {
    ($(struct $name:ident { $($field:ident),* $(,)? })*) => { $(
        impl $crate::bytecode::Bytecode for $name {
            fn write(
                &self,
                writer: &mut $crate::bytecode::Writer<'_>,
            ) -> std::result::Result<(), String> {
                let Self { $($field),* } = self;
                $($crate::bytecode::Bytecode::write($field, writer)?;)*
                Ok(())
            }

            fn read(
                reader: &mut $crate::bytecode::Reader<'_>,
            ) -> std::result::Result<Self, String> {
                $(let $field = $crate::bytecode::Bytecode::read(reader)?;)*
                Ok(Self { $($field),* })
            }
        }
    )* };
    ($(enum $name:ident { $(
        $code:literal $case:ident
            $(( $($item:ident),* ))?
            $({ $($field:ident $(: $path:ident)?),* })?
    ),* $(,)? })*) => { $(
        impl $crate::bytecode::Bytecode for $name {
            fn write(
                &self,
                writer: &mut $crate::bytecode::Writer<'_>,
            ) -> std::result::Result<(), String> {
                match self { $(
                    Self::$case $(( $($item),* ))? $({ $($field),* })? => {
                        writer.code($code);
                        $($($crate::bytecode::Bytecode::write($item, writer)?;)*)?
                        $($($crate::bytecode::write_field!(writer, $field $($path)?);)*)?
                    }
                )* }
                Ok(())
            }

            fn read(
                reader: &mut $crate::bytecode::Reader<'_>,
            ) -> std::result::Result<Self, String> {
                Ok(match reader.code()? {
                    $($code => {
                        $($(let $item = $crate::bytecode::Bytecode::read(reader)?;)*)?
                        $($(let $field = $crate::bytecode::read_field!(reader $($path)?);)*)?
                        Self::$case $(( $($item),* ))? $({ $($field),* })?
                    })*
                    code => return Err(format!("`{}` has no case {code}", stringify!($name))),
                })
            }
        }
    )* };
}
pub(crate) use bytecode;

/// Write one field of a `bytecode!` enum's case.
macro_rules! write_field {
    ($writer:ident, $field:ident) => {
        $crate::bytecode::Bytecode::write($field, $writer)?
    };
    ($writer:ident, $field:ident path) => {
        $writer.file($field)?
    };
}
pub(crate) use write_field;

/// Read one field of a `bytecode!` enum's case.
macro_rules! read_field {
    ($reader:ident) => {
        $crate::bytecode::Bytecode::read($reader)?
    };
    ($reader:ident path) => {
        $reader.file()?
    };
}
pub(crate) use read_field;

/// A dialect's types under their codes, with their fields, as the module's
/// `write_type` and `read_type`.
macro_rules! types {
    ($($code:literal $name:ident { $($field:tt : $bound:ident),* }),* $(,)?) => {
        /// Write `ty`'s code and fields; `false` when it is no type listed
        /// here.
        pub fn write_type(
            ty: &dyn pliron::r#type::Type,
            writer: &mut $crate::bytecode::Writer<'_>,
        ) -> Result<bool, String> {
            $(if let Some(ty) = ty.downcast_ref::<$name>() {
                let $name { $($field: $bound),* } = ty;
                writer.code($code);
                $($crate::bytecode::Bytecode::write($bound, writer)?;)*
                return Ok(true);
            })*
            Ok(false)
        }

        /// Read the fields of the type of `code`; `None` when no type listed
        /// here has it.
        pub fn read_type(
            code: u8,
            reader: &mut $crate::bytecode::Reader<'_>,
        ) -> Result<Option<pliron::r#type::TypeHandle>, String> {
            Ok(Some(match code {
                $($code => {
                    $(let $bound = $crate::bytecode::Bytecode::read(reader)?;)*
                    let ty = $name { $($field: $bound),* };
                    pliron::r#type::Type::instantiate(ty, reader.context()).into()
                })*
                _ => return Ok(None),
            }))
        }

        /// The name of each type listed here.
        #[cfg(test)]
        pub fn type_names() -> Vec<String> {
            vec![$(<$name as pliron::r#type::Type>::get_type_id_static().to_string()),*]
        }
    };
}
pub(crate) use types;

/// A dialect's parameter expressions under their codes, with their fields, as
/// the module's `write_expression` and `read_expression`.
macro_rules! expressions {
    ($($code:literal $name:ident { $($field:tt),* }),* $(,)?) => {
        /// Write `attribute`'s code and fields; `false` when it is no
        /// expression listed here.
        pub fn write_expression(
            attribute: &dyn pliron::attribute::Attribute,
            writer: &mut $crate::bytecode::Writer<'_>,
        ) -> std::result::Result<bool, String> {
            $(if let Some(attribute) = attribute.downcast_ref::<$name>() {
                let _ = &attribute;
                writer.code($code);
                $($crate::bytecode::Bytecode::write(&attribute.$field, writer)?;)*
                return Ok(true);
            })*
            Ok(false)
        }

        /// Read the fields of the expression of `code`; `None` when no
        /// expression listed here has it.
        pub fn read_expression(
            code: u8,
            reader: &mut $crate::bytecode::Reader<'_>,
        ) -> std::result::Result<Option<$crate::kgen::param::ParamKey>, String> {
            Ok(Some(match code {
                $($code => {
                    let attribute = $name {
                        $($field: $crate::bytecode::Bytecode::read(reader)?),*
                    };
                    $crate::kgen::param::ParamKey::new(reader.context(), attribute)
                })*
                _ => return Ok(None),
            }))
        }
    };
}
pub(crate) use expressions;

/// The other attributes of the dialect `$dialect` a section holds once, under
/// their codes.
macro_rules! attributes {
    ($dialect:expr; $($code:literal $name:ident),* $(,)?) => { $(
        impl $crate::bytecode::AttributeEntry for $name {
            const DIALECT: &'static str = $dialect;
            const CODE: u8 = $code;
        }
    )* };
}
pub(crate) use attributes;

bytecode! {
    enum PayloadTyArg { 0 Ty(ty), 1 Val(value), 2 Origin(origin) }
    enum PayloadAddressSpace { 0 Known(space), 1 Expr(space) }
}

impl Bytecode for PayloadDtype {
    fn write(&self, writer: &mut Writer<'_>) -> std::result::Result<(), String> {
        writer.derived(&self.0)
    }

    fn read(reader: &mut Reader<'_>) -> std::result::Result<Self, String> {
        reader.derived().map(Self)
    }
}

impl Bytecode for TypeHandle {
    fn write(&self, writer: &mut Writer<'_>) -> std::result::Result<(), String> {
        writer.section.type_index(writer.ctx, *self)?.write(writer)
    }

    fn read(reader: &mut Reader<'_>) -> std::result::Result<Self, String> {
        let child = reader.child()?;
        reader.table.type_at(reader.ctx, child)
    }
}

impl<T: AttributeEntry> Bytecode for Uniqued<T> {
    fn write(&self, writer: &mut Writer<'_>) -> std::result::Result<(), String> {
        writer
            .section
            .attribute_index(writer.ctx, *self)?
            .write(writer)
    }

    fn read(reader: &mut Reader<'_>) -> std::result::Result<Self, String> {
        let child = reader.child()?;
        reader.table.attribute_at(reader.ctx, child)
    }
}

impl Bytecode for ParamKey {
    fn write(&self, writer: &mut Writer<'_>) -> std::result::Result<(), String> {
        writer
            .section
            .expression_index(writer.ctx, *self)?
            .write(writer)
    }

    fn read(reader: &mut Reader<'_>) -> std::result::Result<Self, String> {
        let child = reader.child()?;
        reader.table.expression_at(reader.ctx, child)
    }
}

impl Bytecode for u64 {
    /// LEB128, as MLIR's variable-width integers are.
    fn write(&self, writer: &mut Writer<'_>) -> std::result::Result<(), String> {
        let mut rest = *self;
        while rest > 0x7f {
            writer.code((rest & 0x7f) as u8 | 0x80);
            rest >>= 7;
        }
        writer.code(rest as u8);
        Ok(())
    }

    fn read(reader: &mut Reader<'_>) -> std::result::Result<Self, String> {
        let mut value = 0;
        for shift in (0..Self::BITS).step_by(7) {
            let byte = reader.code()?;
            let part = Self::from(byte & 0x7f);
            if part << shift >> shift != part {
                break;
            }
            value |= part << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err("a number is too large for its field".to_string())
    }
}

impl Bytecode for u32 {
    fn write(&self, writer: &mut Writer<'_>) -> std::result::Result<(), String> {
        u64::from(*self).write(writer)
    }

    fn read(reader: &mut Reader<'_>) -> std::result::Result<Self, String> {
        narrowed(u64::read(reader)?)
    }
}

impl Bytecode for i64 {
    /// The sign in the lowest bit, as MLIR's signed integers are.
    fn write(&self, writer: &mut Writer<'_>) -> std::result::Result<(), String> {
        ((*self << 1) ^ (*self >> 63)).cast_unsigned().write(writer)
    }

    fn read(reader: &mut Reader<'_>) -> std::result::Result<Self, String> {
        let value = u64::read(reader)?;
        Ok((value >> 1).cast_signed() ^ -((value & 1).cast_signed()))
    }
}

impl Bytecode for i128 {
    fn write(&self, writer: &mut Writer<'_>) -> std::result::Result<(), String> {
        writer.bytes.extend_from_slice(&self.to_le_bytes());
        Ok(())
    }

    fn read(reader: &mut Reader<'_>) -> std::result::Result<Self, String> {
        reader.take().map(Self::from_le_bytes)
    }
}

impl Bytecode for bool {
    fn write(&self, writer: &mut Writer<'_>) -> std::result::Result<(), String> {
        writer.code(u8::from(*self));
        Ok(())
    }

    fn read(reader: &mut Reader<'_>) -> std::result::Result<Self, String> {
        match reader.code()? {
            0 => Ok(false),
            1 => Ok(true),
            code => Err(format!("`bool` has no case {code}")),
        }
    }
}

impl Bytecode for String {
    fn write(&self, writer: &mut Writer<'_>) -> std::result::Result<(), String> {
        (self.len() as u64).write(writer)?;
        writer.bytes.extend_from_slice(self.as_bytes());
        Ok(())
    }

    fn read(reader: &mut Reader<'_>) -> std::result::Result<Self, String> {
        let length = narrowed(u64::read(reader)?)?;
        let (text, rest) = reader
            .bytes
            .split_at_checked(length)
            .ok_or_else(truncated)?;
        reader.bytes = rest;
        Self::from_utf8(text.to_vec()).map_err(|error| error.to_string())
    }
}

impl<T: Bytecode> Bytecode for Vec<T> {
    fn write(&self, writer: &mut Writer<'_>) -> std::result::Result<(), String> {
        (self.len() as u64).write(writer)?;
        self.iter().try_for_each(|item| item.write(writer))
    }

    fn read(reader: &mut Reader<'_>) -> std::result::Result<Self, String> {
        let count = u64::read(reader)?;
        (0..count).map(|_| T::read(reader)).collect()
    }
}

impl<T: Bytecode> Bytecode for Option<T> {
    fn write(&self, writer: &mut Writer<'_>) -> std::result::Result<(), String> {
        self.is_some().write(writer)?;
        self.iter().try_for_each(|item| item.write(writer))
    }

    fn read(reader: &mut Reader<'_>) -> std::result::Result<Self, String> {
        bool::read(reader)?.then(|| T::read(reader)).transpose()
    }
}

scoped_tls::scoped_thread_local! {
    /// The context of the scope a derived encoding runs in.
    static CONTEXT: Context
}
scoped_tls::scoped_thread_local! {
    /// The section [`encoding`] writes.
    static WRITING: RefCell<SectionWriter>
}
scoped_tls::scoped_thread_local! {
    /// The section [`decoding`] reads.
    static READING: Arc<Section>
}

pliron::dict_key!(
    /// The key of the context's [`AttachedSections`] in `aux_data_map`.
    AUX_KEY_ATTACHED_SECTIONS,
    "mojito_attached_sections"
);

/// What a context has read of each section it has attached.
#[derive(Default)]
struct AttachedSections(Vec<Table>);

/// What one context has read of one section.
struct Table {
    section: Arc<Section>,
    /// Each entry, once it is read.
    nodes: Vec<OnceCell<Node>>,
}

impl Table {
    fn type_at(&self, ctx: &Context, index: u32) -> std::result::Result<TypeHandle, String> {
        match self.node(ctx, index, |reader| read_type(reader).map(Node::Type))? {
            Node::Type(ty) => Ok(*ty),
            Node::Expression(_) | Node::Attribute(_) => Err(format!("entry {index} is no type")),
        }
    }

    fn expression_at(&self, ctx: &Context, index: u32) -> std::result::Result<ParamKey, String> {
        match self.node(ctx, index, |reader| {
            read_expression(reader).map(Node::Expression)
        })? {
            Node::Expression(key) => Ok(*key),
            Node::Type(_) | Node::Attribute(_) => {
                Err(format!("entry {index} is no parameter expression"))
            }
        }
    }

    fn attribute_at<T: AttributeEntry>(
        &self,
        ctx: &Context,
        index: u32,
    ) -> std::result::Result<Uniqued<T>, String> {
        let another = || "it is no attribute of the class asked for".to_string();
        let node = self.node(ctx, index, |reader| {
            if (reader.code()?, reader.code()?) != (dialect_position(T::DIALECT)?, T::CODE) {
                return Err(another());
            }
            let key = Uniqued::new(reader.ctx, T::read(reader)?);
            Ok(Node::Attribute(Box::new(key)))
        })?;
        match node {
            Node::Attribute(key) => key.downcast_ref().copied(),
            Node::Type(_) | Node::Expression(_) => None,
        }
        .ok_or_else(|| format!("entry {index}: {}", another()))
    }

    /// The entry at `index`, read by `read` the first time.
    fn node(
        &self,
        ctx: &Context,
        index: u32,
        read: impl FnOnce(&mut Reader<'_>) -> std::result::Result<Node, String>,
    ) -> std::result::Result<&Node, String> {
        let position = index as usize;
        let (Some(cell), Some(entry)) =
            (self.nodes.get(position), self.section.entries.get(position))
        else {
            return Err(format!("the type section has no entry {index}"));
        };
        if let Some(node) = cell.get() {
            return Ok(node);
        }
        let node = read_whole(ctx, self, entry, index, read)
            .map_err(|error| format!("type entry {index} does not decode: {error}"))?;
        Ok(cell.get_or_init(|| node))
    }
}

/// An entry as a context holds it.
enum Node {
    Type(TypeHandle),
    Expression(ParamKey),
    /// The `Uniqued` key of its class.
    Attribute(Box<dyn Any + Send>),
}

/// How one dialect writes and reads its types and expressions, after MLIR's
/// `BytecodeDialectInterface`.
struct DialectInterface {
    name: &'static str,
    write_type: fn(&dyn Type, &mut Writer<'_>) -> std::result::Result<bool, String>,
    read_type: fn(u8, &mut Reader<'_>) -> std::result::Result<Option<TypeHandle>, String>,
    write_expression: fn(&dyn Attribute, &mut Writer<'_>) -> std::result::Result<bool, String>,
    read_expression: fn(u8, &mut Reader<'_>) -> std::result::Result<Option<ParamKey>, String>,
}

/// Each dialect's interface, an entry naming its dialect by position.
const INTERFACES: [DialectInterface; 6] = [
    DialectInterface {
        name: "builtin",
        write_type: write_builtin_type,
        read_type: read_builtin_type,
        write_expression: write_builtin_expression,
        read_expression: read_builtin_expression,
    },
    DialectInterface {
        name: crate::KGEN,
        write_type: crate::kgen::bytecode::write_type,
        read_type: crate::kgen::bytecode::read_type,
        write_expression: crate::kgen::bytecode::write_expression,
        read_expression: crate::kgen::bytecode::read_expression,
    },
    DialectInterface {
        name: crate::LIT,
        write_type: crate::lit::bytecode::write_type,
        read_type: crate::lit::bytecode::read_type,
        write_expression: crate::lit::bytecode::write_expression,
        read_expression: crate::lit::bytecode::read_expression,
    },
    DialectInterface {
        name: crate::POP,
        write_type: crate::pop::bytecode::write_type,
        read_type: crate::pop::bytecode::read_type,
        write_expression: crate::pop::bytecode::write_expression,
        read_expression: crate::pop::bytecode::read_expression,
    },
    DialectInterface {
        name: crate::MOJITO,
        write_type: crate::mojito::bytecode::write_type,
        read_type: crate::mojito::bytecode::read_type,
        write_expression: crate::mojito::bytecode::write_expression,
        read_expression: crate::mojito::bytecode::read_expression,
    },
    DialectInterface {
        name: crate::INTERP,
        write_type: |_, _| Ok(false),
        read_type: |_, _| Ok(None),
        write_expression: crate::interp::write_expression,
        read_expression: crate::interp::read_expression,
    },
];

/// The position in [`INTERFACES`] of the dialect `name`.
fn dialect_position(name: &str) -> std::result::Result<u8, String> {
    INTERFACES
        .iter()
        .zip(0..)
        .find_map(|(interface, position)| (interface.name == name).then_some(position))
        .ok_or_else(|| format!("the dialect `{name}` has no bytecode"))
}

/// Write the entry of `ty`.
fn write_type(ty: TypeHandle, writer: &mut Writer<'_>) -> std::result::Result<(), String> {
    let ty = ty.deref(writer.ctx);
    let id = ty.get_type_id();
    let position = dialect_position(id.dialect.as_ref())?;
    writer.code(position);
    if (INTERFACES[usize::from(position)].write_type)(&*ty, writer)? {
        Ok(())
    } else {
        Err(format!("the type `{id}` has no bytecode"))
    }
}

/// Write the entry of the expression `key`.
fn write_expression(key: ParamKey, writer: &mut Writer<'_>) -> std::result::Result<(), String> {
    let attribute = key.attribute(writer.ctx);
    let id = attribute.get_attr_id();
    let position = dialect_position(id.dialect.as_ref())?;
    writer.code(position);
    if (INTERFACES[usize::from(position)].write_expression)(&*attribute, writer)? {
        Ok(())
    } else {
        Err(format!("the attribute `{id}` has no bytecode"))
    }
}

/// Read the entry of an expression, which is built as it was written, folded
/// or not.
fn read_expression(reader: &mut Reader<'_>) -> std::result::Result<ParamKey, String> {
    let (position, code) = (reader.code()?, reader.code()?);
    let interface = INTERFACES
        .get(usize::from(position))
        .ok_or_else(|| format!("no dialect has the position {position}"))?;
    (interface.read_expression)(code, reader)?
        .ok_or_else(|| format!("the dialect `{}` has no expression {code}", interface.name))
}

/// Read the entry of a type.
fn read_type(reader: &mut Reader<'_>) -> std::result::Result<TypeHandle, String> {
    let (position, code) = (reader.code()?, reader.code()?);
    let interface = INTERFACES
        .get(usize::from(position))
        .ok_or_else(|| format!("no dialect has the position {position}"))?;
    (interface.read_type)(code, reader)?
        .ok_or_else(|| format!("the dialect `{}` has no type {code}", interface.name))
}

/// Write a type of Pliron's own `builtin` dialect.
fn write_builtin_type(ty: &dyn Type, writer: &mut Writer<'_>) -> std::result::Result<bool, String> {
    if let Some(ty) = ty.downcast_ref::<IntegerType>() {
        writer.code(0);
        ty.width().write(writer)?;
        writer.code(match ty.signedness() {
            Signedness::Signless => 0,
            Signedness::Signed => 1,
            Signedness::Unsigned => 2,
        });
        return Ok(true);
    }
    if let Some(ty) = ty.downcast_ref::<FunctionType>() {
        writer.code(1);
        ty.arg_types().write(writer)?;
        ty.res_types().write(writer)?;
        return Ok(true);
    }
    Ok(false)
}

/// Read a type of Pliron's own `builtin` dialect.
fn read_builtin_type(
    code: u8,
    reader: &mut Reader<'_>,
) -> std::result::Result<Option<TypeHandle>, String> {
    Ok(Some(match code {
        0 => {
            let width = u32::read(reader)?;
            let signedness = match reader.code()? {
                0 => Signedness::Signless,
                1 => Signedness::Signed,
                2 => Signedness::Unsigned,
                code => return Err(format!("`Signedness` has no case {code}")),
            };
            IntegerType::get(reader.ctx, width, signedness).into()
        }
        1 => {
            let inputs = Bytecode::read(reader)?;
            let results = Bytecode::read(reader)?;
            FunctionType::get(reader.ctx, inputs, results).into()
        }
        _ => return Ok(None),
    }))
}

/// Write an expression of Pliron's own `builtin` dialect.
fn write_builtin_expression(
    attribute: &dyn Attribute,
    writer: &mut Writer<'_>,
) -> std::result::Result<bool, String> {
    let Some(integer) = attribute.downcast_ref::<IntegerAttr>() else {
        return Ok(false);
    };
    let value = integer.value();
    if value.bw() > u64::BITS as usize {
        return Err(format!("an integer attribute has {} bits", value.bw()));
    }
    writer.code(0);
    TypeHandle::from(integer.get_type()).write(writer)?;
    value.to_u64().write(writer)?;
    Ok(true)
}

/// Read an expression of Pliron's own `builtin` dialect.
fn read_builtin_expression(
    code: u8,
    reader: &mut Reader<'_>,
) -> std::result::Result<Option<ParamKey>, String> {
    if code != 0 {
        return Ok(None);
    }
    let ty = TypeHandle::read(reader)?;
    let value = u64::read(reader)?;
    let ty = TypedHandle::<IntegerType>::from_handle(ty, reader.ctx)
        .map_err(|_| "an integer attribute has no integer type".to_string())?;
    let width = ty.deref(reader.ctx).width() as usize;
    let value = APInt::from_u64(value, bw(width));
    Ok(Some(ParamKey::new(reader.ctx, IntegerAttr::new(ty, value))))
}

/// Read `bytes` whole with `read`, each entry it names below `index`.
fn read_whole<T>(
    ctx: &Context,
    table: &Table,
    bytes: &[u8],
    index: u32,
    read: impl FnOnce(&mut Reader<'_>) -> std::result::Result<T, String>,
) -> std::result::Result<T, String> {
    let mut reader = Reader {
        ctx,
        table,
        bytes,
        index,
    };
    let value = read(&mut reader)?;
    if reader.bytes.is_empty() {
        Ok(value)
    } else {
        Err(format!("{} bytes trail it", reader.bytes.len()))
    }
}

/// `value` as a narrower number.
fn narrowed<T: TryFrom<u64>>(value: u64) -> std::result::Result<T, String> {
    T::try_from(value).map_err(|_| "a number is too large for its field".to_string())
}

fn truncated() -> String {
    "it is truncated".to_string()
}

#[cfg(test)]
mod tests;
