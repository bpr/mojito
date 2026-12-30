//! The bytecode of `lit`'s types and attributes, upstream's
//! `LITDialectBytecode.td`, and of what its declaration ops hold: each one's
//! fields, in the order they are written.

use super::attrs::{LITStructAttr, PayloadField, StructExtractAttr};
use super::origin::{OriginNode, OriginPayload, PayloadIndex, PayloadSeg, PayloadTag, TypedOrigin};
use super::signature::{
    AccessContract, FnOriginMetadata, NestedOriginAccess, OriginAccessSet, PayloadCapture,
    PayloadEnvironment,
};
use super::structs::{ConformanceForm, MemberForm, StructForm};
use super::traits::{RequirementForm, TraitForm};
use super::types::{
    MetaType, OriginMutSlot, OriginSetType, OriginType, RefPackType, RefType, StructType, TraitType,
};
use crate::bytecode::{attributes, bytecode, expressions, types};
use crate::declaration::Witness;

types! {
    0 StructType { symbol: symbol, args: args },
    1 TraitType { 0: names },
    2 MetaType { 0: ty },
    3 OriginType { 0: mutability },
    4 OriginSetType {},
    5 RefType { referent: referent, origin: origin, address_space: space },
    6 RefPackType { elements: elements, origin: origin },
}

attributes! {
    crate::LIT;
    0x80 OriginNode,
}

expressions! {
    0x81 LITStructAttr { fields, spelling, ty },
    0x82 StructExtractAttr { struct_value, field, ty },
}

bytecode! {
    enum OriginMutSlot { 0 Known(mutable), 1 Expr(mutable) }
    enum OriginPayload {
        0 Binder(binder),
        1 SelfRef,
        2 Local(id),
        3 OriginOf(binder),
        4 StaticRoot,
        5 Field { base, name },
        6 Element { base, index },
        7 Interior { base, tag },
        8 Subtree(base),
        9 AnyIndex(base),
        10 Union(origins),
        11 Untracked,
        12 Any,
        13 MutCast(operand),
        14 Unbound,
        15 Implicit { depth, index },
    }
    enum PayloadIndex { 0 Known(index), 1 Expr(index) }
    enum PayloadTag { 0 Known(name), 1 Expr(tag) }
    enum PayloadSeg { 0 Field(name), 1 AnyIndex, 2 Element(index), 3 Interior(tag), 4 Subtree }
    enum PayloadEnvironment { 0 Default, 1 Thin, 2 Capturing(captures) }
    enum NestedOriginAccess { 0 Unrestricted, 1 UncheckedReadOnly, 2 UncheckedReadNone }
}

bytecode! {
    struct PayloadField { name, value }
    struct OriginNode { node, ty }
    struct TypedOrigin { origin, ty }
    struct RefType { referent, origin, address_space }
    struct FnOriginMetadata { implicit_origins, environment }
    struct PayloadCapture { origin, write }
    struct AccessContract { nested, sets }
    struct OriginAccessSet { root, accesses }
    struct StructForm {
        name,
        params,
        canonical_trait,
        register_passable,
        transparent_wrapper,
        linear_type_error_msg,
        extra,
        fields,
        associated_types,
        associated_values,
        conformances,
    }
    struct MemberForm { name, ty }
    struct ConformanceForm { trait_name, conditions, witnesses }
    struct Witness { requirement, member }
    struct TraitForm { name, params, immediate_parents, requirements }
    struct RequirementForm { signature, source_name, extra }
}
