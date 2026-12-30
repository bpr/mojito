//! The bytecode of `kgen`'s types and attributes, upstream's
//! `KGENDialectBytecode.td`: each one's fields, in the order they are written.

use super::decl::FunctionForm;
use super::func::{FnEffects, FnMetadata, PayloadConvention};
use super::ops::Signature;
use super::param::attrs::{
    CastFromBuiltinAttr, CastToBuiltinAttr, ParamDeclRefAttr, ParamIdenticalAttr,
    ParamIndexRefAttr, ParamListAttr, ParamListConcatAttr, ParamListGetAttr, ParamListSizeAttr,
    ParamListTabulateAttr, ParamOperatorAttr, SIMDSplatAttr, UnknownAttr,
};
use super::param::type_attrs::{
    BindParamsAttr, GetBaseTypeNameAttr, GetTypeNameAttr, GetWitnessAttr, IsStructTypeAttr,
    StructFieldIndexByNameAttr, StructFieldNamesAttr, StructFieldTypeByNameAttr,
    StructFieldTypesAttr, TypeConformsToTraitAttr, TypeParamAttr,
};
use super::param::value::{
    PayloadCell, PayloadLane, PayloadMemory, PayloadTarget, PayloadValue, PayloadValueField, Wide,
};
use super::param::{PayloadBinder, PayloadNode, PayloadOp, PayloadPackPredicate, PayloadSlot};
use super::pog::{
    ArgDefaultPayload, BodyConstraint, CallableDefaultPayload, ConstraintOwner, ConstraintPayload,
    DeclExtra, OptionalBinder, OptionalNumber, OptionalType, PassingKind, PayloadOperand,
    PogDefault, PogList, PogMetadata, VariadicKind,
};
use super::types::{
    DTypeType, DeferredType, FuncType, GeneratorType, NeverType, NoneType, ParamListType,
    ParamType, ParamTypeBody, PointerType, SimdDtypeSlot, SimdType, SimdWidthSlot, StringType,
    StructType, TargetType, TypeType, VariantType,
};
use crate::bytecode::{Bytecode, Reader, Writer, attributes, bytecode, expressions, types};
use crate::conformance::TrivialLifecycle;
use crate::declaration::InlineLevel;

types! {
    0 NoneType {},
    1 NeverType {},
    2 StringType {},
    3 DTypeType {},
    4 DeferredType {},
    5 TargetType {},
    6 TypeType {},
    7 SimdType { width: width, dtype: dtype },
    8 PointerType { element: element, address_space: space },
    9 FuncType { values: values, metadata: metadata, args: args },
    10 GeneratorType { inputs: inputs, body: body, params: params, decls: decls },
    11 ParamListType { 0: element },
    12 StructType { 0: elements },
    13 VariantType { 0: alternatives },
    14 ParamType { 0: body },
}

attributes! {
    crate::KGEN;
    0x81 ConstraintPayload,
    0x82 CallableDefaultPayload,
    0x83 ArgDefaultPayload,
}

expressions! {
    0x80 ParamDeclRefAttr { binder, ty },
    0x84 ParamIndexRefAttr { depth, index, ty },
    0x85 UnknownAttr { ty },
    0x86 ParamListAttr { values, ty },
    0x87 ParamListSizeAttr { param_list },
    0x88 ParamListGetAttr { param_list, index, ty },
    0x89 ParamListTabulateAttr { count, element, ty },
    0x8a ParamListConcatAttr { param_lists, ty },
    0x8b ParamOperatorAttr { opcode, operands, ty },
    0x8c ParamIdenticalAttr { operands },
    0x8d CastToBuiltinAttr { arg, ty },
    0x8e CastFromBuiltinAttr { arg, ty },
    0x8f SIMDSplatAttr { arg, ty },
    0x90 TypeParamAttr { type_value, ty },
    0x91 BindParamsAttr { generator, params, ty },
    0x92 TypeConformsToTraitAttr { type_value, trait_type },
    0x93 IsStructTypeAttr { type_value },
    0x94 StructFieldNamesAttr { type_value, ty },
    0x95 StructFieldTypesAttr { type_value, ty },
    0x96 StructFieldIndexByNameAttr { type_value, field_name },
    0x97 StructFieldTypeByNameAttr { type_value, field_name, ty },
    0x98 GetTypeNameAttr { type_value, qualified_builtins },
    0x99 GetBaseTypeNameAttr { type_value },
    0x9a GetWitnessAttr { type_value, trait_symbol, witness_name, ty },
}

bytecode! {
    enum SimdWidthSlot { 0 Known(width), 1 Expr(width) }
    enum SimdDtypeSlot { 0 Known(dtype), 1 Address, 2 Expr(dtype) }
    enum ParamTypeBody {
        0 Binder { binder, bounds, callable_bound, trait_param },
        1 SelfType,
        2 Assoc { base, name, args },
        3 Expr(value),
    }
    enum PassingKind { 0 PosOrKw, 1 Pos, 2 Kw, 3 Implicit, 4 Inferred }
    enum VariadicKind { 0 NotVararg, 1 PosVararg, 2 PackVararg, 3 KwVararg }
    enum PogDefault {
        0 Absent,
        1 Elided,
        2 Value(value),
        3 Type(ty),
        4 Callable(callable),
        5 Argument(argument),
        6 Declared { symbol, arguments },
    }
    enum ConstraintOwner { 0 Decl(position), 1 Function }
    enum ConstraintPayload {
        0 WithMessage { condition, message },
        1 Located { clause, file: path, start, end },
        2 Conforms { operand, trait_name },
        3 PackPredicate { operand, predicate, all },
        4 PackContains { operand, element },
        5 Trivial { lifecycle, operand },
        6 Eq(left, right),
        7 Ne(left, right),
        8 Lt(left, right),
        9 Le(left, right),
        10 Gt(left, right),
        11 Ge(left, right),
        12 And(left, right),
        13 Or(left, right),
        14 Not(inner),
        15 Bool(value),
    }
    enum PayloadOperand {
        0 Param(binder),
        1 Value(value),
        2 Type(ty),
        3 PackLength(elements),
        4 Values(elements),
        5 Expr(value),
    }
    enum CallableDefaultPayload {
        0 Symbol { symbol, arguments },
        1 Parameter(binder),
        2 If { condition, then_value, else_value },
    }
    enum ArgDefaultPayload {
        0 Int(digits),
        1 Float(digits),
        2 Bool(value),
        3 String(text),
        4 None,
        5 Construct { target, arg, parameter, arguments },
        6 Evaluate { function, arguments },
    }
    enum DeclExtra {
        0 Type { owner, slot, trait_param, callable_bound },
        1 Value { owner, slot },
        2 Origin { owner, slot, origin, lit, mlir_origin },
    }
    enum OptionalBinder { 0 Absent, 1 Some(binder) }
    enum OptionalType { 0 Absent, 1 Some(ty) }
    enum OptionalNumber { 0 Absent, 1 Some(number) }
    enum PayloadNode {
        0 Constant(value),
        6 Origin(origin),
    }
    enum TrivialLifecycle { 0 Movable, 1 Copyable, 2 Deinitable }
    enum PayloadPackPredicate { 0 Trivial(lifecycle), 1 Alias(name) }
    enum PayloadSlot { 0 Bound(value), 1 Unbound }
    enum PayloadValue {
        0 Int(value),
        1 UInt(value),
        2 Index(value),
        3 Float(bits),
        4 IntLiteral(digits),
        5 FloatLiteral(digits),
        6 Bool(value),
        7 None,
        8 Str(text),
        9 Tuple(elements),
        10 List(elements),
        11 Dtype(dtype),
        12 Simd { dtype, lanes },
        13 Struct { name, fields },
        14 Variant { alternatives, index, payload },
        15 Pointer { memory, offset },
        16 StoreToMem(elements),
        17 Type(ty),
        18 Trait(names),
        19 KgenString(text),
        20 PopIntLiteral(digits),
        21 PopFloatLiteral(digits),
        22 MlirAttr(text),
        23 KgenTarget(target),
        24 PopArray { element, elements },
        25 Generator { ty, body },
        26 FuncSymbol { symbol, arguments },
        27 RemovedArg,
    }
    enum PayloadLane { 0 Int(value), 1 Float(bits), 2 Bool(value) }
    enum PayloadMemory { 0 Dangling, 1 Slots(cells) }
    enum PayloadCell { 0 Written(value), 1 Empty }
    enum PayloadConvention {
        0 Unspelled,
        1 Imm,
        2 Mut,
        3 Ref,
        4 OwnedInMem,
        5 DeinitMem,
        6 ByrefResult,
        7 ByrefError,
    }
    enum InlineLevel { 0 Automatic, 1 Always, 2 NoDebug, 3 Builtin, 4 Never }
}

bytecode! {
    struct PogList { pogs, body_constraints }
    struct PogMetadata { name, passing, variadic, default }
    struct BodyConstraint { decl, constraint }
    struct PayloadBinder { owner, slot, name }
    struct PayloadValueField { name, value }
    struct PayloadTarget {
        triple,
        stdlib_plugin,
        arch,
        features,
        data_layout,
        index_bit_width,
        simd_bit_width,
    }
    struct FnMetadata { conventions, effects, origins }
    struct FnEffects { throws, refresult }
    struct Signature { symbol, func_type_generator, inline }
    struct FunctionForm { signature, extra }
}

impl Bytecode for PayloadOp {
    fn write(&self, writer: &mut Writer<'_>) -> Result<(), String> {
        writer.derived(&self.0)
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, String> {
        reader.derived().map(Self)
    }
}

impl Bytecode for Wide {
    fn write(&self, writer: &mut Writer<'_>) -> Result<(), String> {
        self.0.write(writer)
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, String> {
        Bytecode::read(reader).map(Self)
    }
}
