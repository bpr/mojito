//! The bytecode of `lit`'s types and attributes, upstream's
//! `LITDialectBytecode.td`, and of what its declaration ops hold: each one's
//! fields, in the order they are written.

use super::attrs::{LITStructAttr, PayloadField, StructExtractAttr};
use super::origin::{
    AnyOriginAttr, ImplicitOriginRefAttr, InteriorOriginAttr, OriginElementAttr, OriginFieldAttr,
    OriginMutCastAttr, OriginSetAttr, OriginSubtreeAttr, OriginUnionAttr, PayloadIndex, PayloadSeg,
    PayloadTag, StaticOriginAttr,
};
use super::signature::{
    AccessContract, FnOriginMetadata, NestedOriginAccess, OriginAccessSet, PayloadCapture,
    PayloadEnvironment,
};
use super::structs::{ConformanceForm, MemberForm, StructForm};
use super::traits::{RequirementForm, TraitForm};
use super::types::{
    MetaType, OriginMutSlot, OriginSetType, OriginType, RefPackType, RefType, StructType, TraitType,
};
use crate::bytecode::{bytecode, expressions, types};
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

expressions! {
    0x81 LITStructAttr { fields, spelling, ty },
    0x82 StructExtractAttr { struct_value, field, ty },
    0x83 AnyOriginAttr { ty },
    0x84 StaticOriginAttr { ty },
    0x85 OriginUnionAttr { operands, ty },
    0x86 OriginSetAttr { operands, ty },
    0x87 OriginMutCastAttr { operand, ty },
    0x88 OriginFieldAttr { base, field, ty },
    0x89 OriginElementAttr { base, index, ty },
    0x8a InteriorOriginAttr { base, user_name, ty },
    0x8b OriginSubtreeAttr { base, ty },
    0x8c ImplicitOriginRefAttr { depth, index, ty },
}

bytecode! {
    enum OriginMutSlot { 0 Known(mutable), 1 Expr(mutable) }
    enum PayloadIndex { 0 Known(index), 1 Expr(index) }
    enum PayloadTag { 0 Known(name), 1 Expr(tag) }
    enum PayloadSeg { 0 Field(name), 1 AnyIndex, 2 Element(index), 3 Interior(tag), 4 Subtree }
    enum PayloadEnvironment { 0 Default, 1 Thin, 2 Capturing(captures) }
    enum NestedOriginAccess { 0 Unrestricted, 1 UncheckedReadOnly, 2 UncheckedReadNone }
}

bytecode! {
    struct PayloadField { name, value }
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
    struct TraitForm { name, params, immediate_parents, linear_type_error_msg, module, requirements }
    struct RequirementForm { signature, source_name, extra }
}
