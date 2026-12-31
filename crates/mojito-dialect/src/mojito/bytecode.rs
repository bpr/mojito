//! The bytecode of the `mojito` dialect's types, and of the attributes that
//! hold what a declaration op has no upstream slot for: each one's fields, in
//! the order they are written.

use pliron::uniqued_any::Uniqued;

use super::integer::IntegerAttr;
use super::origin::{AnyIndexOriginAttr, LocalOriginAttr, OriginOfAttr, SelfOriginAttr};
use super::param::{
    HoleAttr, ParamListContainsAttr, ParamListIndexOfAttr, ParamListSatisfiesAttr, ParamNodeAttr,
    PayloadHole, TypeIsTrivialAttr, UnqualifiedTypeNameAttr,
};
use super::string::StringAttr;
use super::{
    ComptimeListType, Conditions, FnDeclAttr, IndexType, InferType, MetaListType, MetaTupleType,
    OptionalName, PayloadAssociatedParameter, PayloadAssociatedType, PayloadAssociatedValue,
    PayloadDestructor, PayloadMember, PayloadProvidedDefault, RuntimePackType, StructDeclAttr,
    TraitDeclAttr, TraitFnAttr, VariadicPackType,
};
use crate::bytecode::{Bytecode, Reader, Writer, bytecode, expressions, types};
use crate::kgen::param::ParamPayload;

types! {
    0 InferType {},
    1 IndexType {},
    2 RuntimePackType { 0: elements },
    3 VariadicPackType { 0: element },
    4 ComptimeListType { 0: element },
    5 MetaTupleType { 0: elements },
    6 MetaListType { 0: elements },
}

expressions! {
    0x80 ParamNodeAttr { 0 },
    0x81 HoleAttr { kind, token, ty },
    0x82 ParamListSatisfiesAttr { param_list, predicate, all },
    0x83 ParamListContainsAttr { param_list, element },
    0x84 ParamListIndexOfAttr { param_list, element },
    0x85 TypeIsTrivialAttr { lifecycle, type_value },
    0x86 UnqualifiedTypeNameAttr { type_value },
    0x87 LocalOriginAttr { owner, ty },
    0x88 SelfOriginAttr { ty },
    0x89 OriginOfAttr { binder, ty },
    0x8a AnyIndexOriginAttr { base, ty },
    0x8b IntegerAttr { value },
    0x8c StringAttr { value, ty },
}

bytecode! {
    enum PayloadHole { 0 Unknown, 1 Unbound }
    enum OptionalName { 0 Absent, 1 Some(name) }
    enum PayloadAssociatedParameter { 0 Type(binder), 1 Value(binder), 2 Origin(binder) }
}

bytecode! {
    struct ParamPayload { ty, node }
    struct FnDeclAttr { method, synthesized, enclosing, region_binders }
    struct TraitDeclAttr { module }
    struct TraitFnAttr { arity }
    struct StructDeclAttr {
        module,
        declared,
        members,
        explicit_destructors,
        explicit_destroy_declared,
        provided_defaults,
        parameterized_associated_types,
        parameterized_associated_values,
    }
    struct Conditions { conditions }
    struct PayloadMember { member, symbol }
    struct PayloadDestructor { name, raises }
    struct PayloadProvidedDefault { name, arity }
    struct PayloadAssociatedType { name, params, template }
    struct PayloadAssociatedValue { name, params, body }
}

/// The payload itself: the entry of the attribute that holds it is the one it
/// has in a section.
impl Bytecode for Uniqued<ParamPayload> {
    fn write(&self, writer: &mut Writer<'_>) -> Result<(), String> {
        self.get(writer.context()).write(writer)
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, String> {
        let payload = Bytecode::read(reader)?;
        Ok(Self::new(reader.context(), payload))
    }
}
