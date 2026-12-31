//! What the compiler names in the bundled library's own declarations: a
//! struct's parameters and fields, and the families of structs a rule treats
//! alike.

use mojito_ast::lang_items::LangItem;
use mojito_symbol::symbol::struct_template;

/// The declared parameters of `Array[T: AnyType, length: Int]`, which an
/// array literal's construction names its compile-time arguments by.
pub const ARRAY_ELEMENT_PARAM: &str = "T";

pub const ARRAY_LENGTH_PARAM: &str = "length";

/// The own parameter of `Array`'s list-literal initializer, which a
/// display binds to its element count.
pub const ARRAY_LITERAL_SIZE_PARAM: &str = "__literal_size__";

/// The one field of an `AddressSpace`, the `SIMDLength` index its raw
/// spellings read (`address_space._value._mlir_value`).
pub const ADDRESS_SPACE_VALUE_FIELD: &str = "_value";

/// The nominal scalar range family mirroring current Mojo's three private
/// range structs, in `range(...)` arity order (1, 2, 3 arguments).
pub const SCALAR_RANGE_FAMILY: [LangItem; 3] = [
    LangItem::ZeroStartingRange,
    LangItem::SequentialRange,
    LangItem::StridedRange,
];

/// Compiler-private tagged-union storage, the field type of the self-hosted
/// `Variant`.
///
/// It is `!kgen.variant` spelled from bundled standard-library sources
/// only (`var _storage: __VariantStorage[*Ts]`).
pub const VARIANT_STORAGE_TYPE_NAME: &str = "__VariantStorage";

/// Compiler-private case-indexed storage, the field type of every `enum`.
///
/// It is a `!kgen.variant` over the case payload types
/// (`__EnumStorage[*Ts]`), which its operations select by case index, never
/// by type, so cases may share a payload type; upstream's is a library
/// struct over `!kgen.variant`.
pub const ENUM_STORAGE_TYPE_NAME: &str = "__EnumStorage";

/// Whether a struct spells its bound pack element by element.
///
/// The public `Tuple`, `TString`, and `Variant` do, by public name or
/// generated specialization symbol: their identity is that spelling
/// (`Variant[Int, String]`).
pub fn binds_pack_elementwise(name: &str) -> bool {
    let template = struct_template(name);
    [
        LangItem::Tuple.linked(),
        LangItem::TString.linked(),
        LangItem::Variant.name(),
    ]
    .iter()
    .any(|public| template == *public || template.ends_with(&format!("${public}")))
}

/// The member of a `StringLiteral` that reads its `value` parameter, the
/// literal's KGEN string.
pub const LITERAL_VALUE_MEMBER: &str = "value";

/// The member of a `NoneType` that holds its `!kgen.none`.
pub const NONE_VALUE_FIELD: &str = "_value";

/// The storage member of upstream's `SIMD`, `DType`, and `SIMDLength`, whose
/// type is the MLIR type a `__mlir_type[...]` operand reads.
pub const MLIR_VALUE_FIELD: &str = "_mlir_value";
