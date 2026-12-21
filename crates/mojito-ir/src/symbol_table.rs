//! Symbol uses: which of a program's symbols a value names, after MLIR's
//! `SymbolTable::getSymbolUses`, which walks every attribute and type an
//! operation holds, nested, and visits its `SymbolRefAttr`s.
//!
//! Every field that refers to a function or a struct — a call's callee, a
//! selected method or operator, a closure's function, a function constant,
//! a compile-time application, a default's evaluator, a struct type —
//! encodes its spelling as a symbol reference
//! ([`mojito_types::symbol_ref`]). So the walk is structural: it visits the
//! value's serialized form, and a symbol reference that spells a symbol of
//! the table is a use of it. A local, a field, a keyword, or a literal that
//! spells a symbol is not a reference, so it keeps nothing live. Neither is
//! a parameter's binder, which names the declaration that owns it. A leaf
//! whose encoding needs a compilation's context (a check-local binding
//! owner, a source location) names no symbol and is skipped.

use crate::value::Const;
use mojito_ast::lang_items::LangItem;
use mojito_checked::declaration::StructDeclaration;
use mojito_symbol::symbol::member_table_name;
use mojito_types::ct::CtValue;
use mojito_types::symbol_ref::SYMBOL_REF;
use mojito_types::types::{Ty, mentions};
use serde::Serialize;
use serde::ser;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt;

/// A program's symbols, by name, and the uses a walk finds of them: MLIR's
/// `SymbolTable` over a program's MIR or its dialects' ops.
pub struct SymbolTable<'t> {
    names: HashSet<&'t str>,
    /// Bit `n` is set when some name is `n` bytes long, bit 127 for every
    /// longer one, so most strings are rejected before they are hashed.
    lengths: u128,
    /// The uses each type walked so far holds: a type is a uniqued handle
    /// that many registers and slots share.
    types: HashMap<Ty, Vec<&'t str>>,
}

impl<'t> SymbolTable<'t> {
    pub fn new(names: impl IntoIterator<Item = &'t str>) -> Self {
        let names: HashSet<_> = names.into_iter().collect();
        let lengths = names
            .iter()
            .fold(0, |lengths, name| lengths | length_bit(name));
        Self {
            names,
            lengths,
            types: HashMap::new(),
        }
    }

    /// The symbols `value` names anywhere in its structure, each once per
    /// occurrence.
    pub fn uses<T: Serialize + ?Sized>(&self, value: &T) -> Vec<&'t str> {
        let mut walker = Walker {
            table: self,
            uses: Vec::new(),
            reference: false,
        };
        walker.visit(value);
        walker.uses
    }

    /// The symbols the constant `k` names, the functions a closed value
    /// holds included.
    pub fn constant_uses(&self, k: &Const) -> Vec<&'t str> {
        let mut uses = self.uses(k);
        if let Const::Value(value) = k {
            uses.extend(self.closed_function_uses(value));
        }
        uses
    }

    /// The symbols the struct `declaration` names: in its declaration, and
    /// in the types of its fields, as a body's register types name theirs,
    /// so a field's closed `SIMD` keeps its member table.
    pub fn struct_uses(&mut self, declaration: &StructDeclaration) -> Vec<&'t str> {
        let mut uses = self.uses(declaration);
        for (_, ty) in &declaration.fields {
            uses.extend(self.type_uses(ty));
        }
        uses
    }

    /// The symbols the type `ty` names, walked once per table.
    pub fn type_uses(&mut self, ty: &Ty) -> &[&'t str] {
        if !self.types.contains_key(ty) {
            let mut uses = self.uses(ty);
            uses.extend(self.member_table_uses(ty));
            self.types.insert(ty.clone(), uses);
        }
        &self.types[ty]
    }

    /// The table's symbol `name`, when it holds one.
    pub fn lookup(&self, name: &str) -> Option<&'t str> {
        if self.lengths & length_bit(name) == 0 {
            return None;
        }
        self.names.get(name).copied()
    }

    /// The functions the closed value `value` holds, each a symbol constant
    /// it spells as its name.
    pub fn closed_function_uses(&self, value: &CtValue) -> impl Iterator<Item = &'t str> {
        value
            .func_symbols()
            .into_iter()
            .filter_map(|function| self.lookup(&function.symbol))
    }

    /// The member-table declarations the closed `SIMD` types, the string
    /// literals, and the `Bool`s in `ty` use ([`member_table_name`]), which
    /// their serialized spelling does not name as a struct type spells its
    /// name, and the `SIMD` template a program declaring it names by any
    /// `SIMD` type.
    fn member_table_uses(&self, ty: &Ty) -> Vec<&'t str> {
        let tabled = RefCell::new(Vec::new());
        mentions(ty, &|nested| {
            if nested.is_simd() || nested.is_string_literal() || nested.kind().is_bool() {
                tabled.borrow_mut().push(nested.clone());
            }
            false
        });
        let tabled = tabled.into_inner();
        let template = tabled
            .iter()
            .any(|nested| nested.is_simd())
            .then(|| self.lookup(LangItem::Simd.linked()))
            .flatten();
        tabled
            .iter()
            .filter_map(member_table_name)
            .filter_map(|name| self.lookup(&name))
            .chain(template)
            .collect()
    }
}

/// The bit of [`SymbolTable::lengths`] a name of `name`'s length sets.
const fn length_bit(name: &str) -> u128 {
    let length = if name.len() < 127 { name.len() } else { 127 };
    1 << length
}

/// The serializer [`SymbolTable::uses`] walks a value with: the string of
/// every symbol reference is looked up, everything else is passed over.
struct Walker<'w, 't> {
    table: &'w SymbolTable<'t>,
    uses: Vec<&'t str>,
    /// Whether the string being visited is a symbol reference's.
    reference: bool,
}

impl Walker<'_, '_> {
    /// Walk `value`, keeping the uses found before a leaf that cannot be
    /// encoded outside its context stopped it.
    fn visit<T: Serialize + ?Sized>(&mut self, value: &T) {
        // A leaf that fails names no symbol; its siblings are still walked.
        let _ = value.serialize(&mut *self);
    }
}

/// A leaf that cannot be encoded outside its compilation's context.
#[derive(Debug)]
struct Skipped;

impl fmt::Display for Skipped {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a leaf encoded only in context")
    }
}

impl std::error::Error for Skipped {}

impl ser::Error for Skipped {
    fn custom<T: fmt::Display>(_: T) -> Self {
        Self
    }
}

impl ser::Serializer for &mut Walker<'_, '_> {
    type Ok = ();
    type Error = Skipped;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = Self;
    type SerializeStruct = Self;
    type SerializeStructVariant = Self;

    fn serialize_str(self, value: &str) -> Result<(), Skipped> {
        if self.reference {
            self.uses.extend(self.table.lookup(value));
        }
        Ok(())
    }

    fn serialize_bool(self, _: bool) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_i8(self, _: i8) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_i16(self, _: i16) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_i32(self, _: i32) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_i64(self, _: i64) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_i128(self, _: i128) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_u8(self, _: u8) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_u16(self, _: u16) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_u32(self, _: u32) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_u64(self, _: u64) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_u128(self, _: u128) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_f32(self, _: f32) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_f64(self, _: f64) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_char(self, _: char) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_bytes(self, _: &[u8]) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_none(self) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), Skipped> {
        self.visit(value);
        Ok(())
    }

    fn serialize_unit(self) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_unit_struct(self, _: &'static str) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<(), Skipped> {
        Ok(())
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        value: &T,
    ) -> Result<(), Skipped> {
        let reference = std::mem::replace(&mut self.reference, name == SYMBOL_REF);
        self.visit(value);
        self.reference = reference;
        Ok(())
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        value: &T,
    ) -> Result<(), Skipped> {
        self.visit(value);
        Ok(())
    }

    fn serialize_seq(self, _: Option<usize>) -> Result<Self, Skipped> {
        Ok(self)
    }

    fn serialize_tuple(self, _: usize) -> Result<Self, Skipped> {
        Ok(self)
    }

    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self, Skipped> {
        Ok(self)
    }

    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self, Skipped> {
        Ok(self)
    }

    fn serialize_map(self, _: Option<usize>) -> Result<Self, Skipped> {
        Ok(self)
    }

    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self, Skipped> {
        Ok(self)
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self, Skipped> {
        Ok(self)
    }
}

impl ser::SerializeSeq for &mut Walker<'_, '_> {
    type Ok = ();
    type Error = Skipped;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Skipped> {
        self.visit(value);
        Ok(())
    }

    fn end(self) -> Result<(), Skipped> {
        Ok(())
    }
}

impl ser::SerializeTuple for &mut Walker<'_, '_> {
    type Ok = ();
    type Error = Skipped;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Skipped> {
        self.visit(value);
        Ok(())
    }

    fn end(self) -> Result<(), Skipped> {
        Ok(())
    }
}

impl ser::SerializeTupleStruct for &mut Walker<'_, '_> {
    type Ok = ();
    type Error = Skipped;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Skipped> {
        self.visit(value);
        Ok(())
    }

    fn end(self) -> Result<(), Skipped> {
        Ok(())
    }
}

impl ser::SerializeTupleVariant for &mut Walker<'_, '_> {
    type Ok = ();
    type Error = Skipped;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Skipped> {
        self.visit(value);
        Ok(())
    }

    fn end(self) -> Result<(), Skipped> {
        Ok(())
    }
}

impl ser::SerializeMap for &mut Walker<'_, '_> {
    type Ok = ();
    type Error = Skipped;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Skipped> {
        self.visit(key);
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Skipped> {
        self.visit(value);
        Ok(())
    }

    fn end(self) -> Result<(), Skipped> {
        Ok(())
    }
}

impl ser::SerializeStruct for &mut Walker<'_, '_> {
    type Ok = ();
    type Error = Skipped;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        _: &'static str,
        value: &T,
    ) -> Result<(), Skipped> {
        self.visit(value);
        Ok(())
    }

    fn end(self) -> Result<(), Skipped> {
        Ok(())
    }
}

impl ser::SerializeStructVariant for &mut Walker<'_, '_> {
    type Ok = ();
    type Error = Skipped;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        _: &'static str,
        value: &T,
    ) -> Result<(), Skipped> {
        self.visit(value);
        Ok(())
    }

    fn end(self) -> Result<(), Skipped> {
        Ok(())
    }
}
