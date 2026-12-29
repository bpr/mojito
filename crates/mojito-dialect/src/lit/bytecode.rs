//! The bytecode of `lit`'s types and attributes, upstream's
//! `LITDialectBytecode.td`, and of what its declaration ops hold: each one's
//! fields, in the order they are written.

use super::origin::{OriginPayload, PayloadIndex, PayloadSeg, PayloadTag, TypedOrigin};
use super::signature::{
    FnOriginMetadata, PayloadCapture, PayloadEnvironment, PayloadRefArg, PayloadRefSig,
    PayloadSigMutability, SigPayload,
};
use super::structs::{ConformanceForm, MemberForm, StructForm};
use super::traits::{RequirementForm, TraitForm};
use super::types::{
    MetaType, OriginMutSlot, OriginSetType, OriginType, RefPackType, RefType, StructType, TraitType,
};
use crate::bytecode::{attributes, bytecode, types};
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
    0x80 OriginPayload,
    0x81 SigPayload,
}

bytecode! {
    enum OriginMutSlot { 0 Known(mutable), 1 Expr(mutable) }
    enum OriginPayload {
        0 Binder(id),
        1 SelfRef,
        2 Local(id),
        3 OriginOf(id),
        4 StaticRoot,
        5 Field { base, name },
        6 Element { base, index },
        7 Interior { base, tag },
        8 Subtree(base),
        9 AnyIndex(base),
        10 Union(origins),
        11 Untracked(ty),
        12 Any(ty),
        13 MutCast { operand, ty },
        14 Unbound,
        15 Implicit { depth, index },
    }
    enum PayloadIndex { 0 Known(index), 1 Expr(index), 2 Binder(slot) }
    enum PayloadTag { 0 Known(name), 1 Expr(tag), 2 Binder(slot) }
    enum PayloadSeg { 0 Field(name), 1 AnyIndex, 2 Element(index), 3 Interior(tag), 4 Subtree }
    enum PayloadEnvironment { 0 Default, 1 Thin, 2 Capturing(captures) }
    enum PayloadRefArg { 0 Plain, 1 Ref(signature) }
    enum PayloadSigMutability { 0 Immutable, 1 Mutable, 2 BoolParam(slot), 3 Infer }
    enum SigPayload {
        0 SelfArg,
        1 ArgSlot(slot),
        2 Bound(origin),
        3 Static,
        4 Untracked(mutable),
        5 Any(mutable),
        6 Projected { base, path },
        7 Union(origins),
        8 Infer,
    }
}

bytecode! {
    struct TypedOrigin { origin, ty }
    struct FnOriginMetadata { environment, ref_args, ref_result }
    struct PayloadCapture { origin, write }
    struct PayloadRefSig { origin, mutability, address_space }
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
