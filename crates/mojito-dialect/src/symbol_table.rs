//! Symbol uses: which of a program's symbols a value names, after MLIR's
//! `SymbolTable::getSymbolUses`, which walks every attribute and type an
//! operation holds, nested, and visits its `SymbolRefAttr`s.
//!
//! Every field that refers to a function or a struct — a call's callee, a
//! selected method or operator, a closure's function, a function constant,
//! a compile-time application, a default's evaluator, a struct type —
//! encodes its spelling as a symbol reference
//! ([`mojito_types::symbol_ref`]). So the walk is structural: it visits a
//! struct or trait declaration's serialized form, and a signature's, a
//! type's, or a parameter's parts, and a symbol reference that spells a symbol of the
//! table is a use of it. A local, a field, a keyword, or a literal that
//! spells a symbol is not a reference, so it keeps nothing live. Neither is
//! a parameter's binder, which names the declaration that owns it. A leaf
//! whose encoding needs a compilation's context (a check-local binding
//! owner, a source location) names no symbol and is skipped.

use std::cell::RefCell;
use std::collections::HashSet;
use std::fmt;

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::utils::table::HMap;
use serde::Serialize;
use serde::ser;

use mojito_checked::declaration::StructDeclaration;
use mojito_types::param_expr::ParamError;
use mojito_types::symbol_ref::SYMBOL_REF;

use crate::attr_type_walker::HeldPart;
use crate::kgen::module::Callee;
use crate::kgen::param::value::PayloadValue;
use crate::kgen::param::{ParamKey, PayloadNode};
use crate::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use crate::kgen::pog::{
    ArgDefaultKey, ArgDefaultPayload, CallableDefaultKey, CallableDefaultPayload, OptionalType,
    PogDefault,
};
use crate::kgen::types::GeneratorType;
use crate::kgen::utils::{function, mentions};
use crate::lit::structs::StructDeclOp;
use crate::lit::type_decl_info::instance_symbol;
use crate::lit::types::StructType;
use crate::types::{PayloadTyArg, dyn_cast};

/// A program's symbols, by name, and the uses a walk finds of them: MLIR's
/// `SymbolTable` over a program's ops.
pub struct SymbolTable<'t> {
    names: HashSet<&'t str>,
    /// Bit `n` is set when some name is `n` bytes long, bit 127 for every
    /// longer one, so most strings are rejected before they are hashed.
    lengths: u128,
    /// The uses each type walked so far holds, which many registers and
    /// slots share.
    types: HMap<TypeHandle, Vec<&'t str>>,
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
            types: HMap::default(),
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

    /// The symbols the part `part` of an op's attributes names: the one a
    /// symbol or a witness's requirement is, and those its types,
    /// parameters, and values refer to.
    pub fn part_uses(&self, ctx: &Context, part: &HeldPart) -> Result<Vec<&'t str>, ParamError> {
        let uses = RefCell::new(Vec::new());
        part.walk(&mut Replacing::new(ctx, &self.references(&uses)))?;
        let mut uses = uses.into_inner();
        uses.extend(match part {
            HeldPart::Symbol(symbol) => self.lookup(symbol),
            HeldPart::Witness(witness) => self.lookup(&witness.witness_name),
            _ => None,
        });
        Ok(uses)
    }

    /// The symbols the declaration of `callee` names: those its signature and
    /// the `comptime for` indices it is declared under refer to, and those
    /// its arguments' defaults run.
    pub fn callee_uses(&self, ctx: &Context, callee: &Callee) -> Result<Vec<&'t str>, ParamError> {
        let uses = RefCell::new(Vec::new());
        {
            let references = self.references(&uses);
            let mut walk = Replacing::new(ctx, &references);
            walk.ty(callee.signature)?;
            walk.ty(callee.region_binders)?;
            for pog in function(ctx, callee.signature).map_or_default(|func| func.args.pogs) {
                if let PogDefault::Argument(default) = pog.default {
                    references.argument_default(&mut walk, default)?;
                }
            }
        }
        Ok(uses.into_inner())
    }

    /// The symbols the struct `declaration`, whose op is `op`, names: in its
    /// declaration, and in the types of its fields, as a body's register
    /// types name theirs, so a field's closed `SIMD` keeps its member table.
    pub fn struct_uses(
        &mut self,
        ctx: &Context,
        op: StructDeclOp,
        declaration: &StructDeclaration,
    ) -> Result<Vec<&'t str>, ParamError> {
        let mut uses = self.uses(declaration);
        for (_, ty) in op.fields(ctx) {
            uses.extend(self.type_uses(ctx, ty)?);
        }
        Ok(uses)
    }

    /// The symbols the type `ty` of a value names, walked once per table: its
    /// references, and the member tables its closed instances declare.
    pub fn type_uses(&mut self, ctx: &Context, ty: TypeHandle) -> Result<&[&'t str], ParamError> {
        if !self.types.contains_key(&ty) {
            let mut uses = self.argument_uses(ctx, &PayloadTyArg::Ty(ty))?;
            uses.extend(self.member_table_uses(ctx, ty));
            self.types.insert(ty, uses);
        }
        Ok(&self.types[&ty])
    }

    /// The symbols the type, value, or origin `argument` of an attribute
    /// refers to.
    pub fn argument_uses(
        &self,
        ctx: &Context,
        argument: &PayloadTyArg,
    ) -> Result<Vec<&'t str>, ParamError> {
        let uses = RefCell::new(Vec::new());
        Replacing::new(ctx, &self.references(&uses)).ty_arg(argument)?;
        Ok(uses.into_inner())
    }

    /// The table's symbol `name`, when it holds one.
    pub fn lookup(&self, name: &str) -> Option<&'t str> {
        if self.lengths & length_bit(name) == 0 {
            return None;
        }
        self.names.get(name).copied()
    }

    /// The visitor that adds to `uses` each symbol of the table it meets.
    fn references<'v>(&'v self, uses: &'v RefCell<Vec<&'t str>>) -> References<impl Fn(&str) + 'v> {
        References(|symbol: &str| uses.borrow_mut().extend(self.lookup(symbol)))
    }

    /// The declarations the closed `SIMD` types and the string literals of
    /// known text in `ty` have of their own ([`instance_symbol`]), which no
    /// reference in it spells.
    fn member_table_uses(&self, ctx: &Context, ty: TypeHandle) -> Vec<&'t str> {
        let tables = RefCell::new(Vec::new());
        mentions(ctx, ty, &|nested| {
            let name = instance_symbol(ctx, nested);
            tables
                .borrow_mut()
                .extend(name.and_then(|name| self.lookup(&name)));
            false
        });
        tables.into_inner()
    }
}

/// The walk of a type or parameter's symbol references, after
/// `AttrTypeWalker` visiting `SymbolRefAttr`s, each given to its visitor.
///
/// They are a struct type's and value's declaration, a function constant's
/// and an application's function, and a callable parameter's default. It
/// replaces nothing.
pub struct References<F>(pub F);

impl<F: Fn(&str)> References<F> {
    fn refer(&self, symbol: &str) {
        (self.0)(symbol);
    }

    fn callable_default(&self, ctx: &Context, default: CallableDefaultKey) {
        match default.get(ctx) {
            CallableDefaultPayload::Symbol { symbol, .. } => self.refer(symbol),
            CallableDefaultPayload::Parameter(_) => {}
            CallableDefaultPayload::If {
                then_value,
                else_value,
                ..
            } => {
                self.callable_default(ctx, *then_value);
                self.callable_default(ctx, *else_value);
            }
        }
    }

    /// Visit the functions `default`, an argument's in a declaration, runs,
    /// and what it runs them at.
    fn argument_default(
        &self,
        walk: &mut Replacing<'_, Self>,
        default: ArgDefaultKey,
    ) -> Result<(), ParamError> {
        let arguments = match default.get(walk.context()) {
            ArgDefaultPayload::Construct {
                target,
                arg,
                parameter,
                arguments,
            } => {
                self.refer(target);
                if let OptionalType::Some(parameter) = parameter {
                    walk.ty(*parameter)?;
                }
                self.argument_default(walk, *arg)?;
                arguments
            }
            ArgDefaultPayload::Evaluate {
                function,
                arguments,
            } => {
                self.refer(function);
                arguments
            }
            ArgDefaultPayload::Int(_)
            | ArgDefaultPayload::Float(_)
            | ArgDefaultPayload::Bool(_)
            | ArgDefaultPayload::String(_)
            | ArgDefaultPayload::None => return Ok(()),
        };
        arguments
            .iter()
            .try_for_each(|argument| walk.ty_arg(argument).map(|_| ()))
    }
}

impl<F: Fn(&str)> ParameterReplacer for References<F> {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        if let Some(applied) = dyn_cast::<StructType>(ctx, ty) {
            self.refer(&applied.symbol);
        } else if let Some(generator) = dyn_cast::<GeneratorType>(ctx, ty) {
            for pog in &generator.params.pogs {
                if let PogDefault::Callable(default) = &pog.default {
                    self.callable_default(ctx, *default);
                }
            }
        }
        Ok(None)
    }

    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        if let PayloadNode::Apply { function, .. } = &key.get(walk.context()).node {
            self.refer(function);
        }
        Ok(None)
    }

    fn try_replace_value(
        &self,
        _: &mut Replacing<'_, Self>,
        value: &PayloadValue,
    ) -> Replaced<PayloadValue> {
        match value {
            PayloadValue::FuncSymbol { symbol, .. } => self.refer(symbol),
            PayloadValue::Struct { name, .. } => self.refer(name),
            _ => {}
        }
        Ok(None)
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
