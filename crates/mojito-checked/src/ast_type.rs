//! A dialect's type as the check reads one, upstream's `ASTType`
//! (`MojoParser/ASTType.h`): the type's handle, with the queries the parser
//! asks of a type alone.
//!
//! Each query takes the context the handle is a node of, and calls the rule
//! of the dialects' that decides it wherever a pass asks the same question. What
//! a type converts to, and which contract a function fulfills, are asked of a
//! type alone too, and are decided here, as upstream's parser decides them.
//! A query that reads a declaration, whether a type is `Copyable` among them,
//! is the checker's, which holds the declaration tables.

use std::cell::Ref;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_common::literal::{FloatLiteral, IntLiteral};
use mojito_dialect::bytecode::{decoded_type, encoded_type};
use mojito_dialect::display::{PrinterContext, Source};
use mojito_dialect::instantiation;
use mojito_dialect::kgen::declared_params::{computed_spread, type_arguments};
use mojito_dialect::kgen::param::domain::{self, LiteralKind, is_struct};
use mojito_dialect::kgen::param::type_value::resolve;
use mojito_dialect::kgen::param::value::{self, PayloadValue};
use mojito_dialect::kgen::param::{ParamKey, PayloadBinder, PayloadNode, PayloadOp, order};
use mojito_dialect::kgen::parameter_evaluator::parameter_references;
use mojito_dialect::kgen::parameter_replacer::spreads_pack;
use mojito_dialect::kgen::types::{
    DTypeType, DeferredType, FuncType, GeneratorType, NeverType, NoneType, ParamListType,
    ParamType, ParamTypeBody, PointerType, SimdDtypeSlot, SimdType, SimdWidthSlot, StringType,
    StructType as LiteralStructType, TargetType, TypeType, VariantType,
};
use mojito_dialect::kgen::utils;
use mojito_dialect::lit::application::{application, pointer_over, scalar, vector};
use mojito_dialect::lit::origin::{OriginKey, TypedOrigin};
use mojito_dialect::lit::type_decl_info;
use mojito_dialect::lit::types::{
    MetaType, OriginSetType, RefPackType, RefType, StructType, TraitType,
};
use mojito_dialect::mangling;
use mojito_dialect::mojito::IndexType;
use mojito_dialect::mojito::{ComptimeListType, InferType, RuntimePackType, VariadicPackType};
use mojito_dialect::pop::memory;
use mojito_dialect::pop::types::{ArraySizeSlot, ArrayType, FloatLiteralType, IntLiteralType};
use mojito_dialect::reflected_names::unqualified_type_name;
use mojito_dialect::type_facts;
use mojito_dialect::types::{PayloadAddressSpace, PayloadDtype, PayloadTyArg, dyn_cast, isa};
use mojito_dialect::variadic_list;
use mojito_types::ct::CtValue;
use mojito_types::param_expr::{ParamId, ParamOp};
use mojito_types::types::SCALAR_RANGE_FAMILY;
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::Context;
use pliron::r#type::{Type, TypeHandle};

mod conformance;
mod conversions;
mod seam;
mod signature;
mod table;

pub use conformance::ElementAnswer;
pub use seam::Seam;
pub use signature::{SignatureTypes, SpelledArgument, SpelledContract};
pub use table::{TableClauses, TableParam, TableParams, TableType};

/// A type of the program, a node of the compile's one context.
///
/// It has no `==`: a handle's own keeps the sugar a type is spelled with, and
/// two types are compared by [`AstType::is_equal_canon`].
#[derive(Clone, Copy, Debug)]
pub struct AstType(pub TypeHandle);

impl From<TypeHandle> for AstType {
    fn from(ty: TypeHandle) -> Self {
        Self(ty)
    }
}

impl From<AstType> for TypeHandle {
    fn from(ty: AstType) -> Self {
        ty.0
    }
}

/// In a package's records a type is the index of its entry in the dialects'
/// section ([`mojito_dialect::bytecode::encoding`]). It encodes nowhere else,
/// since a handle is a node of its context.
impl serde::Serialize for AstType {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let index = encoded_type(self.0).map_err(serde::ser::Error::custom)?;
        serializer.serialize_u32(index)
    }
}

/// The type of an entry, read into the context the records decode in
/// ([`mojito_dialect::bytecode::decoding`]).
impl<'de> serde::Deserialize<'de> for AstType {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let index = u32::deserialize(deserializer)?;
        decoded_type(index)
            .map(Self)
            .map_err(serde::de::Error::custom)
    }
}

/// The type itself, and its equality.
impl AstType {
    /// The type as a `T`, when it is one: upstream's `dyn_cast<T>`.
    #[must_use]
    pub fn dyn_cast<T: Type>(self, ctx: &Context) -> Option<Ref<'_, T>> {
        dyn_cast(ctx, self.0)
    }

    /// Whether the type is a `T`: upstream's `isa<T>`.
    #[must_use]
    pub fn isa<T: Type>(self, ctx: &Context) -> bool {
        isa::<T>(ctx, self.0)
    }

    /// Whether the two are one type, whatever sugar spells each: upstream's
    /// `isEqualCanon`.
    #[must_use]
    pub fn is_equal_canon(self, ctx: &Context, other: Self) -> bool {
        order::same_type(ctx, self.0, other.0)
    }

    /// Whether the two are one type as a type comparison (`T == Int`) decides
    /// it, an instance of a struct being the struct it instantiates.
    #[must_use]
    pub fn is_same_template(self, ctx: &Context, other: Self) -> bool {
        order::same_template(ctx, self.0, other.0)
    }

    /// Whether `holds` answers for the type or for any type nested in it.
    #[must_use]
    pub fn mentions(self, ctx: &Context, holds: &dyn Fn(Self) -> bool) -> bool {
        utils::mentions(ctx, self.0, &|ty| holds(Self(ty)))
    }
}

/// What a diagnostic shows of the type, upstream's `ASTPrinter`.
///
/// The text is spelled where the diagnostic is raised, since a handle needs
/// its context to be read. A closure's storage struct shows as the closure
/// trait the printer's declarations answer.
impl AstType {
    /// The type as source spells it, for `format!`: upstream's `getAsString`.
    #[must_use]
    pub const fn display(self, printer: PrinterContext<'_>) -> Source<'_, TypeHandle> {
        printer.source(self.0)
    }

    /// The type's name with its parameters, each struct unqualified by its
    /// module and its origins left out.
    #[must_use]
    pub fn unqualified_name(self, printer: PrinterContext<'_>) -> String {
        unqualified_type_name(printer, self.0)
    }
}

/// The types the language names, as the accessors of upstream's shared state
/// give them (`getNoneType`).
impl AstType {
    /// `Scalar[dtype]`.
    #[must_use]
    pub fn scalar(ctx: &Context, dtype: Dtype) -> Self {
        Self(scalar(ctx, dtype))
    }

    /// `Int`.
    #[must_use]
    pub fn int(ctx: &Context) -> Self {
        Self::scalar(ctx, Dtype::Int)
    }

    /// `UInt`.
    #[must_use]
    pub fn uint(ctx: &Context) -> Self {
        Self::scalar(ctx, Dtype::UInt)
    }

    /// `Bool`.
    #[must_use]
    pub fn bool(ctx: &Context) -> Self {
        Self::item(ctx, LangItem::Bool, Vec::new())
    }

    /// `DType`.
    #[must_use]
    pub fn dtype(ctx: &Context) -> Self {
        Self::item(ctx, LangItem::DType, Vec::new())
    }

    /// `SIMDLength`.
    #[must_use]
    pub fn simd_length(ctx: &Context) -> Self {
        Self::item(ctx, LangItem::SimdLength, Vec::new())
    }

    /// `None`.
    #[must_use]
    pub fn none(ctx: &Context) -> Self {
        Self(NoneType::get(ctx).into())
    }

    /// The library's `Error`.
    #[must_use]
    pub fn error(ctx: &Context) -> Self {
        Self::item(ctx, LangItem::Error, Vec::new())
    }

    /// `Never`.
    #[must_use]
    pub fn never(ctx: &Context) -> Self {
        Self(NeverType::get(ctx).into())
    }

    /// `List[element]`.
    #[must_use]
    pub fn list_of(ctx: &Context, element: Self) -> Self {
        Self::item(ctx, LangItem::List, vec![PayloadTyArg::Ty(element.0)])
    }

    /// `Set[element]`, with the hasher it spells, if any.
    #[must_use]
    pub fn set_of(ctx: &Context, element: Self, hasher: Option<Self>) -> Self {
        Self::item_of(ctx, LangItem::Set, [Some(element), hasher])
    }

    /// `Dict[key, value]`, with the hasher it spells, if any.
    #[must_use]
    pub fn dict_of(ctx: &Context, key: Self, value: Self, hasher: Option<Self>) -> Self {
        Self::item_of(ctx, LangItem::Dict, [Some(key), Some(value), hasher])
    }

    /// `Tuple[elements]`, spelled element by element.
    #[must_use]
    pub fn tuple_of(ctx: &Context, elements: Vec<Self>) -> Self {
        Self::item_of(ctx, LangItem::Tuple, elements.into_iter().map(Some))
    }

    /// The type inference has yet to solve.
    #[must_use]
    pub fn infer(ctx: &Context) -> Self {
        Self(InferType::get(ctx).into())
    }

    /// The type of the numeric literal `value`. `None` for a value that is no
    /// literal's.
    #[must_use]
    pub fn of_literal_value(ctx: &Context, value: &CtValue) -> Option<Self> {
        let (item, slot) = match value {
            CtValue::IntLiteral(value) => (
                LangItem::IntLiteral,
                PayloadValue::PopIntLiteral(value.to_string()),
            ),
            CtValue::FloatLiteral(value) => (
                LangItem::FloatLiteral,
                PayloadValue::PopFloatLiteral(value.to_string()),
            ),
            _ => return None,
        };
        let slot = value::constant_of(ctx, slot).ok()?;
        Some(Self::item(ctx, item, vec![PayloadTyArg::Val(slot)]))
    }

    /// The storage of a tuple of the element types `elements`.
    #[must_use]
    pub fn storage_of(ctx: &Context, elements: Vec<Self>) -> Self {
        let elements = elements.into_iter().map(|element| element.0).collect();
        Self(LiteralStructType::get(ctx, elements).into())
    }

    /// The storage of a variant of the types `alternatives`.
    #[must_use]
    pub fn variant_of(ctx: &Context, alternatives: Vec<Self>) -> Self {
        let alternatives = alternatives.into_iter().map(|held| held.0).collect();
        Self(VariantType::get(ctx, alternatives).into())
    }

    /// The collector bound to the element types `elements`.
    #[must_use]
    pub fn runtime_pack(ctx: &Context, elements: Vec<Self>) -> Self {
        let elements = elements.into_iter().map(|element| element.0).collect();
        Self(RuntimePackType::get(ctx, elements).into())
    }

    /// The references at `origin` to values of the types `elements`.
    #[must_use]
    pub fn reference_pack(ctx: &Context, elements: Vec<Self>, origin: TypedOrigin) -> Self {
        let elements = elements.into_iter().map(|element| element.0).collect();
        Self(RefPackType::get(ctx, elements, origin).into())
    }

    /// The `Pointer` over the reference `held`. `None` for an erased argument
    /// of one.
    #[must_use]
    pub fn pointer_over(ctx: &Context, held: &RefType) -> Option<Self> {
        pointer_over(ctx, held).map(Self)
    }

    /// `SIMD[dtype, width]`. `None` for the lane KGEN's `address` is.
    #[must_use]
    pub fn vector(ctx: &Context, dtype: &SimdDtypeSlot, width: &SimdWidthSlot) -> Option<Self> {
        vector(ctx, dtype, width).map(Self)
    }

    /// The type of the string literal whose text is `slot`, a
    /// `!kgen.string`.
    #[must_use]
    pub fn string_literal(ctx: &Context, slot: ParamKey) -> Self {
        Self::item(ctx, LangItem::StringLiteral, vec![PayloadTyArg::Val(slot)])
    }

    /// The type of the string literal `text`.
    ///
    /// # Panics
    ///
    /// Never: a string is a constant.
    #[must_use]
    pub fn string_literal_of(ctx: &Context, text: &str) -> Self {
        let slot = PayloadValue::KgenString(text.to_string());
        Self::string_literal(
            ctx,
            value::constant_of(ctx, slot).expect("a string is a constant"),
        )
    }

    /// The builtin `index`.
    #[must_use]
    pub fn index(ctx: &Context) -> Self {
        Self(IndexType::get(ctx).into())
    }

    /// The builtin `i1`.
    #[must_use]
    pub fn i1(ctx: &Context) -> Self {
        Self(IntegerType::get(ctx, 1, Signedness::Signless).into())
    }

    /// The builtin `ui8`.
    #[must_use]
    pub fn ui8(ctx: &Context) -> Self {
        Self(IntegerType::get(ctx, 8, Signedness::Unsigned).into())
    }

    /// `!kgen.dtype`.
    #[must_use]
    pub fn kgen_dtype(ctx: &Context) -> Self {
        Self(DTypeType::get(ctx).into())
    }

    /// `!kgen.scalar<dtype>`, what a `Scalar[dtype]` stores.
    #[must_use]
    pub fn scalar_storage(ctx: &Context, dtype: Dtype) -> Self {
        Self::lanes(
            ctx,
            SimdWidthSlot::Known(1),
            SimdDtypeSlot::Known(PayloadDtype(dtype)),
        )
    }

    /// The `!kgen.simd` of `width` lanes of `dtype`.
    #[must_use]
    pub fn lanes(ctx: &Context, width: SimdWidthSlot, dtype: SimdDtypeSlot) -> Self {
        Self(SimdType::get(ctx, width, dtype).into())
    }

    /// The `!pop.array` of `size` elements of the type `element`.
    #[must_use]
    pub fn array_storage(ctx: &Context, size: ArraySizeSlot, element: Self) -> Self {
        Self(ArrayType::get(ctx, size, element.0).into())
    }

    /// The `!kgen.pointer` to an `element` in `address_space`.
    #[must_use]
    pub fn kgen_pointer(ctx: &Context, element: Self, address_space: PayloadAddressSpace) -> Self {
        Self(PointerType::get(ctx, element.0, address_space).into())
    }

    /// The type an MLIR name denotes on its own in `__mlir_type` (`index`,
    /// `` `!kgen.scalar<bool>` ``), of those the subset reads. `None` for any
    /// other name.
    ///
    /// It names what `mojito_types::types::mlir_type_named` does, whose last
    /// caller is `mojito-comptime`'s.
    #[must_use]
    pub fn mlir_named(ctx: &Context, name: &str) -> Option<Self> {
        Some(match name {
            "index" => Self::index(ctx),
            "i1" => Self::i1(ctx),
            "ui8" => Self::ui8(ctx),
            "!kgen.dtype" => Self::kgen_dtype(ctx),
            "!kgen.type" => Self(TypeType::get(ctx).into()),
            "!kgen.string" => Self(StringType::get(ctx).into()),
            "!pop.int_literal" => Self(IntLiteralType::get(ctx).into()),
            "!pop.float_literal" => Self(FloatLiteralType::get(ctx).into()),
            "!kgen.deferred" => Self(DeferredType::get(ctx).into()),
            "!kgen.target" => Self(TargetType::get(ctx).into()),
            "!kgen.none" => Self::none(ctx),
            "!lit.origin.set" => Self(OriginSetType::get(ctx).into()),
            _ => {
                return mnemonic_operand(name, "!kgen.scalar<")
                    .and_then(Dtype::from_kgen_mnemonic)
                    .map(|dtype| Self::scalar_storage(ctx, dtype))
                    .or_else(|| Self::lanes_named(ctx, name))
                    .or_else(|| Self::array_storage_named(ctx, name));
            }
        })
    }

    /// The `!kgen.simd<n, lane>` of a literal width over a dtype's mnemonic or
    /// KGEN's `address`.
    fn lanes_named(ctx: &Context, name: &str) -> Option<Self> {
        let (width, lane) = mnemonic_operand(name, "!kgen.simd<")?.split_once(',')?;
        let width = width.trim().parse().ok().filter(|width| *width > 0)?;
        let lane = match lane.trim() {
            "address" => SimdDtypeSlot::Address,
            lane => SimdDtypeSlot::Known(PayloadDtype(Dtype::from_kgen_mnemonic(lane)?)),
        };
        Some(Self::lanes(ctx, SimdWidthSlot::Known(width), lane))
    }

    /// The `!pop.array<n, element>` of a literal size over a type
    /// [`Self::mlir_named`] names.
    fn array_storage_named(ctx: &Context, name: &str) -> Option<Self> {
        let (size, element) = mnemonic_operand(name, "!pop.array<")?.split_once(',')?;
        let size = ArraySizeSlot::Known(size.trim().parse().ok()?);
        Self::mlir_named(ctx, element.trim()).map(|element| Self::array_storage(ctx, size, element))
    }

    /// The struct `item` applied to the type arguments among `arguments`.
    fn item_of(
        ctx: &Context,
        item: LangItem,
        arguments: impl IntoIterator<Item = Option<Self>>,
    ) -> Self {
        let arguments = (arguments.into_iter().flatten())
            .map(|argument| PayloadTyArg::Ty(argument.0))
            .collect();
        Self::item(ctx, item, arguments)
    }

    /// The struct `item` applied to `arguments`.
    fn item(ctx: &Context, item: LangItem, arguments: Vec<PayloadTyArg>) -> Self {
        Self(application(ctx, item.linked(), arguments))
    }
}

/// Structs, and the library structs the language names.
impl AstType {
    /// The struct application the type is, any but a `SIMD`'s.
    #[must_use]
    pub fn non_simd_struct(self, ctx: &Context) -> Option<Ref<'_, StructType>> {
        domain::declared_struct(ctx, self.0)
    }

    /// The struct application the type is, any but a `SIMD`'s or a
    /// `Pointer`'s.
    #[must_use]
    pub fn non_pointer_struct(self, ctx: &Context) -> Option<Ref<'_, StructType>> {
        self.non_simd_struct(ctx).filter(|_| !self.is_pointer(ctx))
    }

    #[must_use]
    pub fn is_bool(self, ctx: &Context) -> bool {
        is_struct(ctx, self.0, LangItem::Bool)
    }

    /// Whether the type is `None`'s: upstream's `isNoneType`.
    #[must_use]
    pub fn is_none_type(self, ctx: &Context) -> bool {
        is_struct(ctx, self.0, LangItem::NoneType)
    }

    #[must_use]
    pub fn is_error(self, ctx: &Context) -> bool {
        is_struct(ctx, self.0, LangItem::Error)
    }

    #[must_use]
    pub fn is_dtype(self, ctx: &Context) -> bool {
        is_struct(ctx, self.0, LangItem::DType)
    }

    #[must_use]
    pub fn is_simd_length(self, ctx: &Context) -> bool {
        domain::is_simd_length(ctx, self.0)
    }

    #[must_use]
    pub fn is_address_space(self, ctx: &Context) -> bool {
        is_struct(ctx, self.0, LangItem::AddressSpace)
    }

    /// Whether the type is the nominal `String`.
    #[must_use]
    pub fn is_nominal_string(self, ctx: &Context) -> bool {
        domain::is_string(ctx, self.0)
    }

    /// The element of a `List`.
    #[must_use]
    pub fn list_element(self, ctx: &Context) -> Option<Self> {
        self.sole_argument(ctx, LangItem::List.linked())
    }

    /// The element of a `Set`, its hasher spelled or not.
    #[must_use]
    pub fn set_element(self, ctx: &Context) -> Option<Self> {
        match *self.type_arguments_of(ctx, LangItem::Set.linked())? {
            [element] | [element, _] => Some(Self(element)),
            _ => None,
        }
    }

    /// The payload of an `Optional`.
    #[must_use]
    pub fn optional_element(self, ctx: &Context) -> Option<Self> {
        self.sole_argument(ctx, LangItem::Optional.linked())
    }

    /// The pointee of an `OwnedPointer`.
    #[must_use]
    pub fn owned_pointer_element(self, ctx: &Context) -> Option<Self> {
        self.sole_argument(ctx, LangItem::OwnedPointer.name())
    }

    /// The key and the value of a `Dict`, its hasher spelled or not.
    #[must_use]
    pub fn dict_elements(self, ctx: &Context) -> Option<(Self, Self)> {
        match *self.type_arguments_of(ctx, LangItem::Dict.linked())? {
            [key, value] | [key, value, _] => Some((Self(key), Self(value))),
            _ => None,
        }
    }

    /// The elements of a `Tuple` spelled element by element.
    #[must_use]
    pub fn tuple_elements(self, ctx: &Context) -> Option<Vec<Self>> {
        let elements = type_facts::tuple_elements(ctx, self.0)?;
        Some(elements.into_iter().map(Self).collect())
    }

    /// The element of an `Array`, its length known or not.
    #[must_use]
    pub fn array_element(self, ctx: &Context) -> Option<Self> {
        self.array_arguments(ctx).map(|(element, _)| element)
    }

    /// The element and the length of an `Array` of a known length.
    #[must_use]
    pub fn array_parts(self, ctx: &Context) -> Option<(Self, i64)> {
        let (element, length) = self.array_arguments(ctx)?;
        match length.get(ctx).node.as_constant()? {
            PayloadValue::Int(length) => Some((element, *length)),
            _ => None,
        }
    }

    /// The family and the dtype of a scalar range struct, by its bare or
    /// module-qualified name, at one known dtype.
    #[must_use]
    pub fn scalar_range_parts(self, ctx: &Context) -> Option<(&'static str, Dtype)> {
        let applied = self.dyn_cast::<StructType>(ctx)?;
        let family = SCALAR_RANGE_FAMILY
            .iter()
            .chain(std::iter::once(&LangItem::FloatStridedRange))
            .map(|family| family.name())
            .find(|family| names(&applied.symbol, family))?;
        match applied.args.as_slice() {
            [PayloadTyArg::Val(dtype)] => {
                domain::dtype_value(dtype.get(ctx).node.as_constant()?).map(|dtype| (family, dtype))
            }
            _ => None,
        }
    }

    /// The element and the length argument of an `Array`.
    #[must_use]
    pub fn array_arguments(self, ctx: &Context) -> Option<(Self, ParamKey)> {
        let applied = self.dyn_cast::<StructType>(ctx)?;
        match applied.args.as_slice() {
            [PayloadTyArg::Ty(element), PayloadTyArg::Val(length)]
                if names(&applied.symbol, LangItem::Array.linked()) =>
            {
                Some((Self(*element), *length))
            }
            _ => None,
        }
    }

    /// The type arguments of an application of the library struct `item`,
    /// each of whose arguments is a type.
    fn type_arguments_of(self, ctx: &Context, item: &str) -> Option<Vec<TypeHandle>> {
        let applied = self.dyn_cast::<StructType>(ctx)?;
        names(&applied.symbol, item)
            .then(|| type_arguments(&applied.args))
            .flatten()
    }

    fn sole_argument(self, ctx: &Context, item: &str) -> Option<Self> {
        match *self.type_arguments_of(ctx, item)? {
            [element] => Some(Self(element)),
            _ => None,
        }
    }
}

/// Vectors, their storage, and the literals that materialize to them.
impl AstType {
    /// The slots of a `SIMD`, known or not.
    #[must_use]
    pub fn simd(self, ctx: &Context) -> Option<SimdType> {
        domain::vector(ctx, self.0)
    }

    #[must_use]
    pub fn is_simd(self, ctx: &Context) -> bool {
        self.simd(ctx).is_some()
    }

    /// Whether the type is a `SIMD` of a bound width, known or symbolic: any
    /// but the hole `SIMD[dtype, _]` leaves for its value to infer.
    #[must_use]
    pub fn is_sized_vector(self, ctx: &Context) -> bool {
        self.simd(ctx)
            .is_some_and(|vector| !conversions::infers_width(ctx, &vector))
    }

    /// The dtype and the lane count of a `SIMD` that knows both.
    #[must_use]
    pub fn known_simd(self, ctx: &Context) -> Option<(Dtype, i64)> {
        domain::known(ctx, &self.simd(ctx)?)
    }

    #[must_use]
    pub fn is_int(self, ctx: &Context) -> bool {
        self.known_simd(ctx) == Some((Dtype::Int, 1))
    }

    #[must_use]
    pub fn is_uint(self, ctx: &Context) -> bool {
        self.known_simd(ctx) == Some((Dtype::UInt, 1))
    }

    #[must_use]
    pub fn is_float64(self, ctx: &Context) -> bool {
        self.known_simd(ctx) == Some((Dtype::Float64, 1))
    }

    /// Whether the type is `Int`, `UInt`, or `Float64`, whose operators the
    /// check types on a path of their own. Unlike [`domain::is_host_scalar`]
    /// it leaves out their storage, no type of a source operand.
    #[must_use]
    pub fn has_host_scalar_value(self, ctx: &Context) -> bool {
        matches!(
            self.known_simd(ctx),
            Some((Dtype::Int | Dtype::UInt | Dtype::Float64, 1))
        )
    }

    /// The dtype and the lane count of a `SIMD` that knows both, or of the
    /// scalar a numeric literal materializes to.
    #[must_use]
    pub fn simd_shape(self, ctx: &Context) -> Option<(Dtype, i64)> {
        self.literal_shape(ctx).or_else(|| self.known_simd(ctx))
    }

    /// The slots of a `SIMD`, known or not, or those of the scalar a numeric
    /// literal materializes to.
    #[must_use]
    pub fn simd_slots(self, ctx: &Context) -> Option<SimdType> {
        self.simd(ctx).or_else(|| {
            let (dtype, width) = self.literal_shape(ctx)?;
            Some(SimdType {
                width: SimdWidthSlot::Known(width),
                dtype: SimdDtypeSlot::Known(PayloadDtype(dtype)),
            })
        })
    }

    /// Whether the type is a `SIMD` of one lane, whatever its dtype.
    #[must_use]
    pub fn is_scalar_simd(self, ctx: &Context) -> bool {
        self.simd(ctx)
            .is_some_and(|held| held.width == SimdWidthSlot::Known(1))
    }

    /// The dtype of a `SIMD` of one lane, when it is known.
    #[must_use]
    pub fn scalar_simd_dtype(self, ctx: &Context) -> Option<Dtype> {
        self.known_simd(ctx)
            .and_then(|(dtype, lanes)| (lanes == 1).then_some(dtype))
    }

    /// The `!kgen.simd` a `SIMD` stores.
    #[must_use]
    pub fn simd_storage(self, ctx: &Context) -> Option<Self> {
        type_facts::simd_storage(ctx, self.0).map(Self)
    }

    /// The type LLVM translation sees: a vector's `!kgen.simd`, as upstream's
    /// `LowerKGENToLLVM` lowers the `SIMD` struct to its field, and any other
    /// type itself.
    #[must_use]
    pub fn translated_vector(self, ctx: &Context) -> Self {
        self.simd_storage(ctx).unwrap_or(self)
    }

    /// The slots of a `!kgen.simd`, but for a pointer's `address` lanes.
    #[must_use]
    pub fn storage_slots(self, ctx: &Context) -> Option<SimdType> {
        domain::storage(ctx, self.0)
    }

    /// The slots of a `SIMD` or of its storage, whose constants and lanes are
    /// the same.
    #[must_use]
    pub fn held_vector(self, ctx: &Context) -> Option<SimdType> {
        domain::held_vector(ctx, self.0)
    }

    /// The `value` argument of a literal's type of the kind `kind`.
    #[must_use]
    pub fn literal_slot(self, ctx: &Context, kind: LiteralKind) -> Option<ParamKey> {
        domain::literal_slot(ctx, self.0).and_then(|(found, slot)| (found == kind).then_some(slot))
    }

    #[must_use]
    pub fn is_string_literal(self, ctx: &Context) -> bool {
        type_decl_info::is_string_literal(ctx, self.0)
    }

    #[must_use]
    pub fn is_int_literal(self, ctx: &Context) -> bool {
        self.literal_slot(ctx, LiteralKind::Int).is_some()
    }

    #[must_use]
    pub fn is_float_literal(self, ctx: &Context) -> bool {
        self.literal_slot(ctx, LiteralKind::Float).is_some()
    }

    #[must_use]
    pub fn is_numeric_literal(self, ctx: &Context) -> bool {
        domain::is_numeric_literal(ctx, self.0)
    }

    /// The value of an integer literal whose type carries it.
    #[must_use]
    pub fn int_literal_value(self, ctx: &Context) -> Option<IntLiteral> {
        let slot = self.literal_slot(ctx, LiteralKind::Int)?;
        match slot.get(ctx).node.as_constant()? {
            PayloadValue::PopIntLiteral(digits) => value::int_literal(digits).ok(),
            _ => None,
        }
    }

    /// The value of a float literal whose type carries it.
    #[must_use]
    pub fn float_literal_value(self, ctx: &Context) -> Option<FloatLiteral> {
        let slot = self.literal_slot(ctx, LiteralKind::Float)?;
        match slot.get(ctx).node.as_constant()? {
            PayloadValue::PopFloatLiteral(text) => value::float_literal(text).ok(),
            _ => None,
        }
    }

    /// The type with each literal type in it the runtime type that literal
    /// materializes to when no context selects another.
    #[must_use]
    pub fn default_literal(self, ctx: &Context) -> Self {
        Self(instantiation::default_literal(ctx, self.0))
    }

    /// Whether a value of the type fills every lane of a vector of `dtype`.
    ///
    /// An integer literal fits any lane and a float literal a float or an
    /// open one, whose fit the instantiation judges. A `Bool` fits a `bool`
    /// lane, and any other value is a vector of one lane of the same dtype.
    #[must_use]
    pub fn splats_to(self, ctx: &Context, dtype: &SimdDtypeSlot) -> bool {
        let known = match dtype {
            SimdDtypeSlot::Known(dtype) => Some(dtype.0),
            SimdDtypeSlot::Address | SimdDtypeSlot::Expr(_) => None,
        };
        match domain::literal_slot(ctx, self.0) {
            Some((LiteralKind::Int, _)) => return true,
            Some((LiteralKind::Float, _)) => return known.is_none_or(Dtype::is_float),
            Some((LiteralKind::String, _)) | None => {}
        }
        if self.is_bool(ctx) {
            return known == Some(Dtype::Bool);
        }
        self.simd(ctx).is_some_and(|held| {
            held.width == SimdWidthSlot::Known(1) && same_dtype(ctx, &held.dtype, dtype)
        })
    }

    /// The scalar a numeric literal materializes to.
    fn literal_shape(self, ctx: &Context) -> Option<(Dtype, i64)> {
        match domain::literal_slot(ctx, self.0)?.0 {
            LiteralKind::Int => Some((Dtype::Int, 1)),
            LiteralKind::Float => Some((Dtype::Float64, 1)),
            LiteralKind::String => None,
        }
    }
}

/// Pointers and references.
impl AstType {
    /// Whether the type is a `Pointer` whose arguments spell the reference it
    /// holds.
    #[must_use]
    pub fn is_pointer(self, ctx: &Context) -> bool {
        memory::holds_reference(ctx, self.0)
    }

    /// The `!lit.ref` a `Pointer` holds.
    #[must_use]
    pub fn pointer_lit_ref(self, ctx: &Context) -> Option<RefType> {
        memory::pointer_struct(ctx, self.0)?.reference(ctx)
    }

    /// The `!lit.ref` a `Pointer` holds, or the one the type is, when a
    /// pointer could hold it.
    #[must_use]
    pub fn pointer_or_lit_ref(self, ctx: &Context) -> Option<RefType> {
        type_facts::pointer_or_lit_ref(ctx, self.0)
    }

    /// The `!lit.ref`s of two `Pointer`s, or of two references.
    #[must_use]
    pub fn matching_pointer_parts(self, ctx: &Context, other: Self) -> Option<(RefType, RefType)> {
        (self.isa::<RefType>(ctx) == other.isa::<RefType>(ctx))
            .then(|| {
                self.pointer_or_lit_ref(ctx)
                    .zip(other.pointer_or_lit_ref(ctx))
            })
            .flatten()
    }

    /// The pointee of a `Pointer`.
    #[must_use]
    pub fn pointer_element(self, ctx: &Context) -> Option<Self> {
        self.pointer_lit_ref(ctx)
            .map(|reference| Self(reference.referent))
    }

    /// The pointee and the address space of a `Pointer`, a `!kgen.pointer`,
    /// or a `!lit.ref`.
    #[must_use]
    pub fn address_parts(self, ctx: &Context) -> Option<(Self, PayloadAddressSpace)> {
        memory::address_parts(ctx, self.0).map(|(element, space)| (Self(element), space))
    }

    /// The address space of a `Pointer`, a `!kgen.pointer`, or a `!lit.ref`.
    #[must_use]
    pub fn pointer_address_space(self, ctx: &Context) -> Option<PayloadAddressSpace> {
        memory::address_space(ctx, self.0)
    }

    /// The pointee of a `!kgen.pointer`.
    #[must_use]
    pub fn kgen_pointee(self, ctx: &Context) -> Option<Self> {
        self.dyn_cast::<PointerType>(ctx)
            .map(|pointer| Self(pointer.element))
    }

    /// The type a reference (`!lit.ref`) refers to.
    #[must_use]
    pub fn referent(self, ctx: &Context) -> Option<Self> {
        self.dyn_cast::<RefType>(ctx)
            .map(|reference| Self(reference.referent))
    }

    /// The loan-tracked origins the type names.
    #[must_use]
    pub fn named_origins(self, ctx: &Context) -> Vec<OriginKey> {
        type_facts::named_origins(ctx, self.0)
    }

    /// The type with its origins erased, as an instance's key holds it.
    #[must_use]
    pub fn erase_origins(self, ctx: &Context) -> Self {
        Self(type_facts::erase_origins(ctx, self.0))
    }
}

/// Function types and generators.
impl AstType {
    /// The signature of a function type, generic or not.
    #[must_use]
    pub fn callable(self, ctx: &Context) -> Option<FuncType> {
        utils::function(ctx, self.0)
    }

    /// The generator a generic function's type is.
    #[must_use]
    pub fn generic_func(self, ctx: &Context) -> Option<Ref<'_, GeneratorType>> {
        self.dyn_cast::<GeneratorType>(ctx)
            .filter(|generator| isa::<FuncType>(ctx, generator.body))
    }

    /// Whether a value of the type is a function value: a function's, or a
    /// generic one's that declares origins alone.
    #[must_use]
    pub fn is_runtime_function(self, ctx: &Context) -> bool {
        utils::function(ctx, self.0).is_some()
            && !type_decl_info::is_parametric_function(ctx, self.0)
    }

    /// The generator the type is, when applying it yields no function.
    #[must_use]
    pub fn value_generator(self, ctx: &Context) -> Option<Ref<'_, GeneratorType>> {
        self.dyn_cast::<GeneratorType>(ctx)
            .filter(|generator| !isa::<FuncType>(ctx, generator.body))
    }

    /// The function type, generic or not, the type is or, a type parameter,
    /// is bounded by.
    #[must_use]
    pub fn callable_contract(self, ctx: &Context) -> Option<Self> {
        mangling::callable_contract(ctx, self.0).map(Self)
    }
}

/// Packs and the collectors that hold them.
impl AstType {
    /// Whether the type spreads a pack (`*Ts`).
    #[must_use]
    pub fn is_pack_spread(self, ctx: &Context) -> bool {
        spreads_pack(ctx, self.0)
    }

    /// The list the type spreads, when it is one computed from packs still
    /// open.
    #[must_use]
    pub fn list_spread(self, ctx: &Context) -> Option<ParamKey> {
        computed_spread(ctx, self.0)
    }

    /// The type of a raw parameter list of `element`s (`KGENParamList[T]`).
    #[must_use]
    pub fn param_list(ctx: &Context, element: Self) -> Self {
        Self(ParamListType::get(ctx, element.0).into())
    }

    /// The element type of a raw parameter list.
    #[must_use]
    pub fn param_list_element(self, ctx: &Context) -> Option<Self> {
        self.dyn_cast::<ParamListType>(ctx).map(|list| Self(list.0))
    }

    /// The element types a heterogeneous collector is bound to.
    #[must_use]
    pub fn runtime_pack_elements(self, ctx: &Context) -> Option<Vec<Self>> {
        self.dyn_cast::<RuntimePackType>(ctx)
            .map(|pack| pack.0.iter().copied().map(Self).collect())
    }

    /// The element type a positional collector's storage repeats, a pack's
    /// spread while the pack is a parameter.
    #[must_use]
    pub fn collected_element(self, ctx: &Context) -> Option<Self> {
        self.dyn_cast::<VariadicPackType>(ctx)
            .map(|pack| Self(pack.0))
    }

    /// Whether a `VariadicPack` owns its elements; `None` for any other type.
    #[must_use]
    pub fn variadic_pack_owned(self, ctx: &Context) -> Option<bool> {
        variadic_list::pack_owned(ctx, self.0)
    }

    /// The pack a collector's type spreads while the pack is a parameter.
    #[must_use]
    pub fn collector_pack_spread(self, ctx: &Context) -> Option<Self> {
        if let Some(pack) = self.dyn_cast::<VariadicPackType>(ctx) {
            return Some(Self(pack.0)).filter(|pack| pack.is_pack_spread(ctx));
        }
        variadic_list::pack_spread(ctx, self.0).map(Self)
    }

    /// Whether the type is a heterogeneous collector's: a `VariadicPack`, or
    /// an owned collector's pack storage.
    #[must_use]
    pub fn is_heterogeneous_collector(self, ctx: &Context) -> bool {
        if let Some(pack) = self.dyn_cast::<VariadicPackType>(ctx) {
            return spreads_pack(ctx, pack.0);
        }
        if let Some(storage) = self.dyn_cast::<LiteralStructType>(ctx) {
            return matches!(storage.0.as_slice(), [sole] if spreads_pack(ctx, *sole));
        }
        self.isa::<RuntimePackType>(ctx) || self.variadic_pack_owned(ctx).is_some()
    }
}

/// Compiler-private storage.
impl AstType {
    /// The elements of a tuple's storage (`!kgen.struct`).
    #[must_use]
    pub fn storage_elements(self, ctx: &Context) -> Option<Vec<Self>> {
        self.dyn_cast::<LiteralStructType>(ctx)
            .map(|storage| storage.0.iter().copied().map(Self).collect())
    }

    /// The alternatives of a variant's storage (`!kgen.variant`).
    #[must_use]
    pub fn variant_alternatives(self, ctx: &Context) -> Option<Vec<Self>> {
        self.dyn_cast::<VariantType>(ctx)
            .map(|storage| storage.0.iter().copied().map(Self).collect())
    }

    /// The parts of storage that holds several values, of a compile-time list,
    /// or of the element types a collector is bound to. `None` for any other
    /// type.
    #[must_use]
    pub fn held_parts(self, ctx: &Context) -> Option<Vec<Self>> {
        self.storage_elements(ctx)
            .or_else(|| self.variant_alternatives(ctx))
            .or_else(|| self.runtime_pack_elements(ctx))
            .or_else(|| {
                self.dyn_cast::<ComptimeListType>(ctx)
                    .map(|list| vec![Self(list.0)])
            })
    }
}

/// Metatypes, and the parameters a type is or names.
impl AstType {
    /// The type `body` spells.
    #[must_use]
    pub fn param(ctx: &Context, body: ParamTypeBody) -> Self {
        Self(ParamType::get(ctx, body).into())
    }

    /// `Self`, the type conforming to a trait, in the trait's own scope.
    #[must_use]
    pub fn self_type(ctx: &Context) -> Self {
        Self::param(ctx, ParamTypeBody::SelfType)
    }

    /// The associated type `name` of `base`, applied to `args` when it is
    /// parameterized.
    #[must_use]
    pub fn associated(ctx: &Context, base: Self, name: &str, args: Vec<PayloadTyArg>) -> Self {
        let name = name.to_string();
        Self::param(
            ctx,
            ParamTypeBody::Assoc {
                base: base.0,
                name,
                args,
            },
        )
    }

    /// The type the parameter `key` denotes ([`resolve`]).
    #[must_use]
    pub fn denoted(ctx: &Context, key: ParamKey) -> Self {
        Self(resolve(ctx, key))
    }

    /// The type of the composition of `traits`, read as a type.
    #[must_use]
    pub fn trait_type(ctx: &Context, traits: Vec<String>) -> Self {
        Self(TraitType::get(ctx, traits).into())
    }

    /// The type whose metatype `AnyStruct[...]` the type is.
    #[must_use]
    pub fn metatype_instance(self, ctx: &Context) -> Option<Self> {
        let instance = self.dyn_cast::<MetaType>(ctx)?.0;
        (!isa::<TraitType>(ctx, instance)).then_some(Self(instance))
    }

    /// Whether the type is a type parameter, a pack's spread among them.
    #[must_use]
    pub fn is_type_parameter(self, ctx: &Context) -> bool {
        self.type_binder(ctx).is_some()
    }

    /// Whether the type is an associated type of an open one (`C.Element`).
    #[must_use]
    pub fn is_associated(self, ctx: &Context) -> bool {
        self.dyn_cast::<ParamType>(ctx)
            .is_some_and(|held| matches!(held.0, ParamTypeBody::Assoc { .. }))
    }

    /// The metatype `AnyTrait[...]` of the composition of `traits`.
    #[must_use]
    pub fn trait_metatype(ctx: &Context, traits: Vec<String>) -> Self {
        Self(MetaType::get(ctx, Self::trait_type(ctx, traits).0).into())
    }

    /// The traits a trait's metatype `AnyTrait[...]` composes.
    #[must_use]
    pub fn metatype_traits(self, ctx: &Context) -> Option<Vec<String>> {
        let composition = self.dyn_cast::<MetaType>(ctx)?.0;
        dyn_cast::<TraitType>(ctx, composition).map(|held| held.0.clone())
    }

    /// Whether the type is that of a type or a trait read as a value, which no
    /// run-time value has.
    #[must_use]
    pub fn is_metatype(self, ctx: &Context) -> bool {
        self.isa::<MetaType>(ctx) || self.isa::<TraitType>(ctx) || self.isa::<TypeType>(ctx)
    }

    /// The traits every type of a trait type conforms to: the trait type's
    /// own, or the bound of the trait-valued parameter the type reads.
    #[must_use]
    pub fn trait_type_bound(self, ctx: &Context) -> Option<Vec<String>> {
        if let Some(held) = self.dyn_cast::<TraitType>(ctx) {
            return Some(held.0.clone());
        }
        let bound = dyn_cast::<MetaType>(ctx, self.expression(ctx)?.get(ctx).ty)?.0;
        dyn_cast::<TraitType>(ctx, bound).map(|held| held.0.clone())
    }

    /// Whether the type names something only an instantiation resolves.
    #[must_use]
    pub fn is_symbolic(self, ctx: &Context) -> bool {
        utils::is_parametric(ctx, self.0)
    }

    /// Whether inference has yet to solve a type in the type.
    #[must_use]
    pub fn contains_infer(self, ctx: &Context) -> bool {
        self.mentions(ctx, &|ty| ty.isa::<InferType>(ctx))
    }

    /// Whether the type names the parameter `binder` where no signature in it
    /// declares it, as upstream's `collectParameterReferences` reports one.
    #[must_use]
    pub fn names_binder(self, ctx: &Context, binder: &ParamId) -> bool {
        parameter_references(ctx, &PayloadTyArg::Ty(self.0)).is_ok_and(|references| {
            references.iter().any(|reference| {
                *reference.owner == *binder.owner && reference.slot == binder.slot as u64
            })
        })
    }

    /// The condition and the arms of a conditional type (`Int if n > 0 else
    /// Float64`) whose condition is still open.
    #[must_use]
    pub fn conditional_parts(self, ctx: &Context) -> Option<(ParamKey, Self, Self)> {
        match &self.expression(ctx)?.get(ctx).node {
            PayloadNode::Op {
                op: PayloadOp(ParamOp::Cond),
                operands,
            } => match operands.as_slice() {
                [condition, then_ty, else_ty] => Some((
                    *condition,
                    Self(resolve(ctx, *then_ty)),
                    Self(resolve(ctx, *else_ty)),
                )),
                _ => None,
            },
            _ => None,
        }
    }

    #[must_use]
    pub fn is_conditional(self, ctx: &Context) -> bool {
        self.conditional_parts(ctx).is_some()
    }

    /// The pack and the index the type is an element of, while the pack is a
    /// parameter.
    #[must_use]
    pub fn pack_element(self, ctx: &Context) -> Option<(ParamKey, ParamKey)> {
        match &self.expression(ctx)?.get(ctx).node {
            PayloadNode::ListGet { list, index } => Some((*list, *index)),
            _ => None,
        }
    }

    /// The type parameter the type is, a pack's spread among them.
    #[must_use]
    pub fn type_binder(self, ctx: &Context) -> Option<PayloadBinder> {
        match &self.dyn_cast::<ParamType>(ctx)?.0 {
            ParamTypeBody::Binder { binder, .. } => Some(binder.clone()),
            _ => None,
        }
    }

    /// The traits every type the type parameter the type is stands for
    /// conforms to.
    #[must_use]
    pub fn type_binder_bounds(self, ctx: &Context) -> Option<Vec<String>> {
        match &self.dyn_cast::<ParamType>(ctx)?.0 {
            ParamTypeBody::Binder { bounds, .. } => Some(bounds.clone()),
            _ => None,
        }
    }

    /// The pack the type spreads.
    #[must_use]
    pub fn pack_binder(self, ctx: &Context) -> Option<PayloadBinder> {
        self.type_binder(ctx).filter(|_| self.is_pack_spread(ctx))
    }

    /// The type parameter the type is, when no callable contract bounds it, so
    /// that a value of it is whatever its traits say.
    #[must_use]
    pub fn unbounded_type_binder(self, ctx: &Context) -> Option<PayloadBinder> {
        match &self.dyn_cast::<ParamType>(ctx)?.0 {
            ParamTypeBody::Binder {
                binder,
                callable_bound: None,
                ..
            } => Some(binder.clone()),
            _ => None,
        }
    }

    /// The function type a type parameter is bounded by.
    #[must_use]
    pub fn callable_bound(self, ctx: &Context) -> Option<Self> {
        match &self.dyn_cast::<ParamType>(ctx)?.0 {
            ParamTypeBody::Binder { callable_bound, .. } => callable_bound.map(Self),
            _ => None,
        }
    }

    /// Whether the type is `Self`, the type conforming to a trait, in the
    /// trait's own scope.
    #[must_use]
    pub fn is_self_type(self, ctx: &Context) -> bool {
        self.dyn_cast::<ParamType>(ctx)
            .is_some_and(|held| matches!(held.0, ParamTypeBody::SelfType))
    }

    /// The expression a type denotes that is no type parameter, `Self`, or
    /// associated type.
    #[must_use]
    pub fn expression(self, ctx: &Context) -> Option<ParamKey> {
        match &self.dyn_cast::<ParamType>(ctx)?.0 {
            ParamTypeBody::Expr(key) => Some(*key),
            _ => None,
        }
    }
}

/// How a value of the type is held.
impl AstType {
    /// Whether the type is the builtin `i1`.
    #[must_use]
    pub fn is_i1(self, ctx: &Context) -> bool {
        self.dyn_cast::<IntegerType>(ctx)
            .is_some_and(|held| held.width() == 1 && held.signedness() == Signedness::Signless)
    }

    /// Whether `Copyable.copy` on a value of the type has no callee.
    #[must_use]
    pub fn builtin_copy_is_value_read(self, ctx: &Context) -> bool {
        type_decl_info::builtin_copy_is_value_read(ctx, self.0)
    }

    /// Whether the type is a compiler-known one upstream declares
    /// `TrivialRegisterPassable`.
    #[must_use]
    pub fn trivially_register_passable_leaf(self, ctx: &Context) -> bool {
        type_decl_info::is_trivially_register_passable_leaf(ctx, self.0)
    }

    /// Whether a body reads a value parameter of the type from a frame slot,
    /// where it reads any other as a `kgen.param.constant`.
    #[must_use]
    pub fn binder_read_takes_slot(self, ctx: &Context) -> bool {
        self.isa::<VariadicPackType>(ctx) || self.isa::<ParamListType>(ctx)
    }
}

/// Whether two dtype slots of vectors hold one dtype.
fn same_dtype(ctx: &Context, left: &SimdDtypeSlot, right: &SimdDtypeSlot) -> bool {
    match (left, right) {
        (SimdDtypeSlot::Expr(left), SimdDtypeSlot::Expr(right)) => order::same(ctx, *left, *right),
        (left, right) => left == right,
    }
}

/// What the MLIR spelling `name` holds between `head` and its `>`.
fn mnemonic_operand<'n>(name: &'n str, head: &str) -> Option<&'n str> {
    name.strip_prefix(head)?.strip_suffix('>')
}

/// Whether `symbol` is the library struct `item`, by its bare or
/// module-qualified name.
fn names(symbol: &str, item: &str) -> bool {
    symbol
        .strip_suffix(item)
        .is_some_and(|module| module.is_empty() || module.ends_with('$'))
}

#[cfg(test)]
mod tests;
