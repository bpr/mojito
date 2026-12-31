//! The constant payload: one [`PayloadValue`] form per kind of compile-time
//! value, each documented with the upstream attribute it stands for.
//!
//! A value is held inline rather than uniqued: the constant node holding it
//! is itself uniqued, so equal constants already share one key. A value an
//! aggregate, a variant, or frozen memory holds is a constant of its own, as
//! upstream's aggregates hold typed attributes. [`nested`] makes each, typed by
//! its value, so two aggregates of equal values are one value.

use pliron::builtin::types::IntegerType;
use pliron::context::Context;
use pliron::derive::{CloneIntoContext, StableHash, format};
use pliron::input_err_noloc;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_common::literal::{FloatLiteral, IntLiteral};
use mojito_symbol::symbol::is_nominal_instance;

use super::constants::{DTypeConstantAttr, DeferredAttr, NoneAttr};
use super::domain::LiteralKind;
use super::error::ParamError;
use super::lane::CtLane;
use super::simd::SIMDAttr;
use super::{ParamKey, PayloadNode, domain, generator, spelled_param};
use crate::display::{Held, source};
use crate::kgen::types::{DTypeType, StringType, TypeType, VariantType};
use crate::kgen::utils::{is_parametric, is_parametric_argument, parametric_in};
use crate::lit::application::simd;
use crate::lit::origin::cast_to;
use crate::lit::types::{MetaType, StructType, TraitType};
use crate::mojito::integer::IntegerAttr;
use crate::mojito::param::ParamNodeAttr;
use crate::mojito::string::StringAttr;
use crate::mojito::{InferType, MetaListType, MetaTupleType};
use crate::named_types;
use crate::pop::types::{ArraySizeSlot, ArrayType};
use crate::types::{PayloadTyArg, dyn_cast, isa};

/// A closed compile-time value.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadValue {
    /// A compile-time tuple.
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    Tuple(Vec<ParamKey>),
    /// A compile-time list.
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    List(Vec<ParamKey>),
    /// A frozen struct instance: `#kgen.struct` over its fields.
    ///
    /// An `IntLiteral`, a `FloatLiteral`, and a `StringLiteral` are one of no
    /// field, whose type holds the number or the text ([`literal_of_type`]).
    #[format("`<` $name ` [` vec($fields, CharSpace(`,`)) `]>`")]
    Struct {
        name: String,
        fields: Vec<PayloadValueField>,
    },
    /// `#kgen.variant`: alternative `index`, with its payload if it has
    /// one (zero or one element).
    #[format(
        "`<[` vec($alternatives, CharSpace(`,`)) `], ` $index ` [` vec($payload, CharSpace(`,`)) `]>`"
    )]
    Variant {
        alternatives: Vec<TypeHandle>,
        index: u64,
        payload: Vec<ParamKey>,
    },
    /// Frozen compile-time memory and a pointer's element offset into it.
    #[format("`<` $memory `, ` $offset `>`")]
    Pointer { memory: PayloadMemory, offset: i64 },
    /// `#interp.store_to_mem`: the referent.
    StoreToMem(ParamKey),
    /// `#kgen.type`.
    Type(TypeHandle),
    /// A trait or a `&` composition of traits (`!lit.trait`).
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    Trait(Vec<String>),
    /// `#pop.array`.
    #[format("`<` $element ` [` vec($elements, CharSpace(`,`)) `]>`")]
    PopArray {
        element: TypeHandle,
        elements: Vec<ParamKey>,
    },
    /// `#kgen.gen<body> : !kgen.generator<…>`: the parameters live in the
    /// generator type, as upstream's do. The type is built over the
    /// value's parameters as they are, not re-owned, so its binders are the
    /// ones the body names.
    #[format("`<` $ty `, ` $body `>`")]
    Generator { ty: TypeHandle, body: ParamKey },
    /// `#kgen.func.symbol`, with the arguments its bracket bound.
    #[format("`<` $symbol ` [` vec($arguments, CharSpace(`,`)) `]>`")]
    FuncSymbol {
        symbol: String,
        arguments: Vec<PayloadTyArg>,
    },
    /// Upstream's `_REMOVED_ARG`.
    RemovedArg,
}

impl PayloadValue {
    /// The elements a compile-time collection read sees, in order: a list's
    /// elements, a pack's, and those a frozen bundled collection holds.
    /// `None` for any other value.
    pub fn iteration_elements(&self, ctx: &Context) -> Option<Vec<ParamKey>> {
        match self {
            Self::Tuple(values) | Self::List(values) => Some(values.clone()),
            _ => self.frozen_elements(ctx),
        }
    }

    /// The field `wanted` of a frozen struct instance.
    pub fn field(&self, wanted: &str) -> Option<ParamKey> {
        match self {
            Self::Struct { fields, .. } => fields
                .iter()
                .find(|field| field.name == wanted)
                .map(|field| field.value),
            _ => None,
        }
    }

    /// The values directly below this one: an aggregate's elements, a
    /// variant's payload, or the written cells of frozen memory.
    pub(crate) fn held(&self) -> Vec<ParamKey> {
        match self {
            Self::Struct { fields, .. } => fields.iter().map(|field| field.value).collect(),
            Self::Tuple(values)
            | Self::List(values)
            | Self::PopArray {
                elements: values, ..
            }
            | Self::Variant {
                payload: values, ..
            } => values.clone(),
            Self::StoreToMem(value) => vec![*value],
            Self::Pointer { memory, .. } => memory.written().collect(),
            _ => Vec::new(),
        }
    }

    /// The elements of a frozen `Array`, `List`, `Set`, or `Dict` (its
    /// entries' keys), in insertion order; `None` for one whose storage is
    /// not fully initialized.
    fn frozen_elements(&self, ctx: &Context) -> Option<Vec<ParamKey>> {
        let Self::Struct { name, .. } = self else {
            return None;
        };
        let is = |item: LangItem| is_nominal_instance(name, item.linked());
        if is(LangItem::Array) {
            match self.field("_array")?.value(ctx)? {
                Self::PopArray { elements, .. } => Some(elements.clone()),
                _ => None,
            }
        } else if is(LangItem::List) {
            let ScalarValue::Int(len) = self.field("_len")?.as_scalar(ctx)? else {
                return None;
            };
            if len == 0 {
                return Some(Vec::new());
            }
            let pointer = ["_storage", "_alloc", "_ptr"]
                .into_iter()
                .try_fold(self, |value, name| value.field(name)?.value(ctx))?;
            let Self::Pointer {
                memory: PayloadMemory::Slots(cells),
                offset,
            } = pointer
            else {
                return None;
            };
            let start = usize::try_from(*offset).ok()?;
            let end = start.checked_add(usize::try_from(len).ok()?)?;
            cells
                .get(start..end)?
                .iter()
                .map(PayloadCell::written)
                .collect()
        } else if is(LangItem::Set) {
            self.field("items")?.value(ctx)?.frozen_elements(ctx)
        } else if is(LangItem::Dict) {
            let entries = self.field("entries")?.value(ctx)?.frozen_elements(ctx)?;
            entries
                .into_iter()
                .map(|entry| entry.value(ctx)?.field("key"))
                .collect()
        } else {
            None
        }
    }
}

/// The scalar a constant is, as a fold tells one kind from another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScalarValue {
    /// An `Int`.
    Int(i64),
    /// A `UInt`.
    UInt(u64),
    /// An MLIR `index`.
    Index(i64),
    /// A `Float64`.
    Float(f64),
    /// A `Bool`.
    Bool(bool),
}

/// The number or the text of a constant literal of the library's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiteralValue<'c> {
    Int(&'c IntLiteral),
    Float(&'c FloatLiteral),
    String(&'c str),
}

/// The scalar and vector constants: one constructor per kind, each typed by the
/// library's type of it, and what a fold reads of one, as upstream's folds read
/// a `SIMDAttr` and an `IntegerAttr`.
impl ParamKey {
    /// The `Int` `value`, upstream's `SIMDAttr::getScalarIndex`.
    pub fn int(ctx: &Context, value: i64) -> Self {
        Self::vector(ctx, Dtype::Int, &[CtLane::Int(value.into())])
    }

    /// The `UInt` `value`.
    pub fn uint(ctx: &Context, value: u64) -> Self {
        Self::vector(ctx, Dtype::UInt, &[CtLane::Int(value.into())])
    }

    /// The MLIR `index` `value`.
    pub fn index(ctx: &Context, value: i64) -> Self {
        IntegerAttr::get(ctx, value)
    }

    /// The `Float64` `value`.
    pub fn float64(ctx: &Context, value: f64) -> Self {
        Self::vector(ctx, Dtype::Float64, &[CtLane::Float(value.to_bits())])
    }

    /// The `Bool` `value`, upstream's `SIMDAttr::getScalarBool`.
    pub fn boolean(ctx: &Context, value: bool) -> Self {
        let lane = CtLane::Bool(value);
        SIMDAttr::get(ctx, named_types::bool(ctx), Dtype::Bool, &[lane])
    }

    /// The unmaterialized integer literal `value`, of the `IntLiteral` it alone
    /// types.
    pub fn int_literal(ctx: &Context, value: &IntLiteral) -> Self {
        literal(
            ctx,
            LangItem::IntLiteral,
            named_types::int_literal(ctx, value),
        )
    }

    /// The unmaterialized float literal `value`, of the `FloatLiteral` it alone
    /// types.
    pub fn float_literal(ctx: &Context, value: &FloatLiteral) -> Self {
        let ty = named_types::float_literal(ctx, value);
        literal(ctx, LangItem::FloatLiteral, ty)
    }

    /// The string literal `text`, of the `StringLiteral` it alone types.
    pub fn string_literal(ctx: &Context, text: impl Into<String>) -> Self {
        let ty = named_types::string_literal(ctx, text);
        literal(ctx, LangItem::StringLiteral, ty)
    }

    /// The string `text` of the type `!kgen.string`.
    pub fn kgen_string(ctx: &Context, text: impl Into<String>) -> Self {
        StringAttr::get(ctx, StringType::get(ctx).into(), text)
    }

    /// Upstream's `#kgen.none`.
    pub fn none(ctx: &Context) -> Self {
        Self::new(ctx, NoneAttr)
    }

    /// The vector of `lanes` of `dtype`.
    pub fn vector(ctx: &Context, dtype: Dtype, lanes: &[CtLane]) -> Self {
        let ty = simd(ctx, dtype, lanes.len() as i64);
        SIMDAttr::get(ctx, ty, dtype, lanes)
    }

    /// The scalar the constant is, a one-lane `bool` vector's truth among them;
    /// `None` for any other vector, one lane of a dtype no [`ScalarValue`] names
    /// among them, and for any other value.
    pub fn as_scalar(self, ctx: &Context) -> Option<ScalarValue> {
        if let Some(index) = self.dyn_cast::<IntegerAttr>(ctx) {
            return Some(ScalarValue::Index(index.value));
        }
        let (dtype, lanes) = self.lanes(ctx)?;
        let [lane] = lanes.as_slice() else {
            return None;
        };
        match (dtype, lane) {
            (Dtype::Int, CtLane::Int(value)) => i64::try_from(*value).ok().map(ScalarValue::Int),
            (Dtype::UInt, CtLane::Int(value)) => u64::try_from(*value).ok().map(ScalarValue::UInt),
            (Dtype::Float64, CtLane::Float(bits)) => {
                Some(ScalarValue::Float(f64::from_bits(*bits)))
            }
            (Dtype::Bool, CtLane::Bool(value)) => Some(ScalarValue::Bool(*value)),
            _ => None,
        }
    }

    /// The dtype and lanes of a vector constant. `None` for a scalar
    /// ([`Self::as_scalar`]) but a `bool` lane typed as a `SIMD` or its storage,
    /// which only its type tells from a `Bool`, and for any other value.
    pub fn as_vector(self, ctx: &Context) -> Option<(Dtype, Vec<CtLane>)> {
        match self.as_scalar(ctx) {
            Some(ScalarValue::Bool(_)) if domain::held_vector(ctx, self.ty(ctx)).is_some() => {
                self.lanes(ctx)
            }
            Some(_) => None,
            None => self.lanes(ctx),
        }
    }

    /// The dtype and lanes of a constant of a lane type, an `index`'s, an
    /// `i1`'s, and a `ui8`'s one lane among them.
    pub fn lanes(self, ctx: &Context) -> Option<(Dtype, Vec<CtLane>)> {
        if let Some(held) = self.dyn_cast::<SIMDAttr>(ctx) {
            return Some((held.dtype()?, held.lanes()));
        }
        let (dtype, lane) = match self.dyn_cast::<IntegerAttr>(ctx) {
            Some(index) => (Dtype::Int, CtLane::Int(index.value.into())),
            None => self.builtin_lane(ctx)?,
        };
        Some((dtype, vec![lane]))
    }

    /// The truth of a `Bool` or a one-lane `bool` vector, upstream's
    /// `SIMDAttr::getAsBool`.
    pub fn as_bool(self, ctx: &Context) -> Option<bool> {
        match self.lanes(ctx)?.1.as_slice() {
            [CtLane::Bool(value)] => Some(*value),
            _ => None,
        }
    }

    /// The value of an `index` or an `Int`, upstream's `getScalarIndexValue`.
    pub fn as_index(self, ctx: &Context) -> Option<i64> {
        match self.as_scalar(ctx)? {
            ScalarValue::Int(value) | ScalarValue::Index(value) => Some(value),
            _ => None,
        }
    }

    /// The number or the text of a constant `IntLiteral`, `FloatLiteral`, or
    /// `StringLiteral`, which its type holds.
    pub fn as_literal(self, ctx: &Context) -> Option<LiteralValue<'_>> {
        match self.value(ctx)? {
            PayloadValue::Struct { fields, .. } if fields.is_empty() => {}
            _ => return None,
        }
        let (kind, slot) = domain::literal_slot(ctx, self.ty(ctx))?;
        match kind {
            LiteralKind::Int => slot.as_pop_int(ctx).map(LiteralValue::Int),
            LiteralKind::Float => slot.as_pop_float(ctx).map(LiteralValue::Float),
            LiteralKind::String => slot.as_kgen_string(ctx).map(LiteralValue::String),
        }
    }

    /// The text of a `!kgen.string` constant.
    pub fn as_kgen_string(self, ctx: &Context) -> Option<&str> {
        self.dyn_cast::<StringAttr>(ctx)
            .filter(|held| isa::<StringType>(ctx, held.ty))
            .map(|held| held.value.as_str())
    }

    /// The text of a constant `StringLiteral` or `String`.
    pub fn as_string(self, ctx: &Context) -> Option<&str> {
        match self.as_literal(ctx) {
            Some(LiteralValue::String(text)) => Some(text),
            Some(_) => None,
            None => self
                .dyn_cast::<StringAttr>(ctx)
                .filter(|held| !isa::<StringType>(ctx, held.ty))
                .map(|held| held.value.as_str()),
        }
    }

    /// The text of any string constant.
    pub fn as_text(self, ctx: &Context) -> Option<&str> {
        self.as_kgen_string(ctx).or_else(|| self.as_string(ctx))
    }

    /// Whether the key is `None`, or the library's `NoneType` of it.
    pub fn is_none(self, ctx: &Context) -> bool {
        self.isa::<NoneAttr>(ctx)
            || self.is_constant(ctx) && domain::is_struct(ctx, self.ty(ctx), LangItem::NoneType)
    }

    /// The dtype a `!kgen.dtype` constant is.
    pub fn as_dtype(self, ctx: &Context) -> Option<Dtype> {
        self.dyn_cast::<DTypeConstantAttr>(ctx)
            .map(|held| held.dtype.0)
    }

    /// The text of a `!kgen.deferred` constant.
    pub fn as_deferred(self, ctx: &Context) -> Option<&str> {
        self.dyn_cast::<DeferredAttr>(ctx)
            .map(|held| held.attr.as_str())
    }

    /// The integer a constant denotes, an `Int`'s, a `UInt`'s, an `index`'s, or
    /// an exact literal's; a `#pop` literal attribute denotes none.
    pub fn as_integer(self, ctx: &Context) -> Option<IntLiteral> {
        match self.as_scalar(ctx) {
            Some(ScalarValue::Int(value) | ScalarValue::Index(value)) => Some(value.into()),
            Some(ScalarValue::UInt(value)) => Some(value.into()),
            Some(_) => None,
            None => match self.as_literal(ctx)? {
                LiteralValue::Int(value) => Some(value.clone()),
                _ => None,
            },
        }
    }

    /// Whether this is a constant an op's fold reads: a built-in scalar or
    /// literal, a vector, or a struct or `!pop.array` constant of scalars and
    /// vectors.
    pub fn is_folded(self, ctx: &Context) -> bool {
        match self.as_literal(ctx) {
            Some(literal) => !matches!(literal, LiteralValue::String(_)),
            None if matches!(self.as_scalar(ctx), Some(ScalarValue::Index(_))) => false,
            _ => self.is_folded_part(ctx),
        }
    }

    /// The lanes of the closed `pop.simd_shuffle` mask this value is: a
    /// `#pop.array` of `index` elements, each a single-field struct lowered to
    /// its field down to an `index` (an `Array[SIMDLength, n]`'s storage), as
    /// the pin lowers a struct attribute before its verifier reads the mask.
    /// `None` when an element lowers to no `index`.
    pub fn mask_lanes(self, ctx: &Context) -> Option<Vec<usize>> {
        fn lane(ctx: &Context, element: ParamKey) -> Option<usize> {
            if let Some(ScalarValue::Index(lane)) = element.as_scalar(ctx) {
                return usize::try_from(lane).ok();
            }
            match element.value(ctx)? {
                PayloadValue::Struct { fields, .. } => match fields.as_slice() {
                    [field] => lane(ctx, field.value),
                    _ => None,
                },
                _ => None,
            }
        }
        match self.value(ctx)? {
            PayloadValue::PopArray { elements, .. } => {
                elements.iter().map(|element| lane(ctx, *element)).collect()
            }
            _ => None,
        }
    }

    /// The constant with each function symbol it holds, itself or a leaf of an
    /// aggregate, a variant's payload, or frozen memory, and the arguments its
    /// bracket bound replaced by what `named` answers, each constant of the type
    /// it had. An expression is itself.
    ///
    /// # Errors
    ///
    /// The first error `named` raises.
    pub fn map_func_symbols<E>(
        self,
        ctx: &Context,
        named: &mut impl FnMut(
            &str,
            &[PayloadTyArg],
        ) -> std::result::Result<(String, Vec<PayloadTyArg>), E>,
    ) -> std::result::Result<Self, E> {
        let Some(value) = self.value(ctx) else {
            return Ok(self);
        };
        let mut child = |key: &Self| key.map_func_symbols(ctx, &mut *named);
        let mapped = match value {
            PayloadValue::FuncSymbol { symbol, arguments } => {
                let (symbol, arguments) = named(symbol, arguments)?;
                PayloadValue::FuncSymbol { symbol, arguments }
            }
            PayloadValue::Struct { name, fields } => PayloadValue::Struct {
                name: name.clone(),
                fields: fields
                    .iter()
                    .map(|field| {
                        Ok(PayloadValueField {
                            name: field.name.clone(),
                            value: child(&field.value)?,
                        })
                    })
                    .collect::<std::result::Result<_, E>>()?,
            },
            PayloadValue::Tuple(values) => PayloadValue::Tuple(
                (values.iter().map(child)).collect::<std::result::Result<_, E>>()?,
            ),
            PayloadValue::List(values) => PayloadValue::List(
                (values.iter().map(child)).collect::<std::result::Result<_, E>>()?,
            ),
            PayloadValue::PopArray { element, elements } => PayloadValue::PopArray {
                element: *element,
                elements: (elements.iter().map(child)).collect::<std::result::Result<_, E>>()?,
            },
            PayloadValue::Variant {
                alternatives,
                index,
                payload,
            } => PayloadValue::Variant {
                alternatives: alternatives.clone(),
                index: *index,
                payload: (payload.iter().map(child)).collect::<std::result::Result<_, E>>()?,
            },
            PayloadValue::StoreToMem(value) => PayloadValue::StoreToMem(child(value)?),
            PayloadValue::Pointer {
                memory: PayloadMemory::Slots(cells),
                offset,
            } => PayloadValue::Pointer {
                memory: PayloadMemory::Slots(
                    cells
                        .iter()
                        .map(|cell| match cell {
                            PayloadCell::Written(value) => child(value).map(PayloadCell::Written),
                            PayloadCell::Empty => Ok(PayloadCell::Empty),
                        })
                        .collect::<std::result::Result<_, E>>()?,
                ),
                offset: *offset,
            },
            _ => return Ok(self),
        };
        Ok(constant(ctx, self.ty(ctx), mapped))
    }

    /// The function symbols this constant holds, in the order
    /// [`Self::map_func_symbols`] visits them.
    pub fn func_symbols(self, ctx: &Context) -> Vec<&str> {
        match self.value(ctx) {
            Some(PayloadValue::FuncSymbol { symbol, .. }) => vec![symbol],
            Some(value) => (value.held().into_iter())
                .flat_map(|key| key.func_symbols(ctx))
                .collect(),
            None => Vec::new(),
        }
    }

    /// Whether this is a constant and `declared` holds of every struct instance
    /// it names, itself or below it.
    pub fn all_structs(self, ctx: &Context, declared: &impl Fn(&str) -> bool) -> bool {
        let Some(value) = self.value(ctx) else {
            return self.is_constant(ctx);
        };
        let named = match value {
            PayloadValue::Struct { name, .. } => self.as_literal(ctx).is_some() || declared(name),
            _ => true,
        };
        named && (value.held().into_iter()).all(|key| key.all_structs(ctx, declared))
    }

    /// The constant typed by its value alone, when its class or its type says
    /// what that is: a lane's or a string's storage is of the library's type, a
    /// `String` a `StringLiteral`, and any other constant itself. `None` for an
    /// expression, and for a value [`type_of`] types.
    pub(super) fn owned(self, ctx: &Context) -> Option<Self> {
        if self.value(ctx).is_some() {
            return self.as_literal(ctx).is_some().then_some(self);
        }
        self.is_constant(ctx).then(|| {
            self.owned_lanes(ctx)
                .or_else(|| Some(Self::string_literal(ctx, self.as_string(ctx)?)))
                .unwrap_or(self)
        })
    }

    /// Whether an aggregate a fold reads may hold this value.
    fn is_folded_part(self, ctx: &Context) -> bool {
        if let Some((_, lanes)) = self.lanes(ctx) {
            return !lanes.is_empty();
        }
        match self.value(ctx) {
            Some(PayloadValue::Struct { fields, .. }) => {
                self.as_literal(ctx).is_none()
                    && fields.iter().all(|field| field.value.is_folded_part(ctx))
            }
            Some(PayloadValue::PopArray { elements, .. }) => {
                elements.iter().all(|element| element.is_folded_part(ctx))
            }
            _ => false,
        }
    }
}

/// One frozen struct field.
#[format("$name `: ` $value")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadValueField {
    pub name: String,
    pub value: ParamKey,
}

/// The memory of a frozen pointer: dangling, or one cell per slot.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadMemory {
    Dangling,
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    Slots(Vec<PayloadCell>),
}

impl PayloadMemory {
    /// The value of each slot that holds one, in order.
    pub fn written(&self) -> impl Iterator<Item = ParamKey> {
        let cells = match self {
            Self::Dangling => &[][..],
            Self::Slots(cells) => cells,
        };
        cells.iter().filter_map(PayloadCell::written)
    }
}

/// One slot of frozen memory: written, or never written or moved out.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadCell {
    Written(ParamKey),
    Empty,
}

impl PayloadCell {
    /// The value the slot holds.
    pub const fn written(&self) -> Option<ParamKey> {
        match self {
            Self::Written(value) => Some(*value),
            Self::Empty => None,
        }
    }
}

/// The type of `value`, read off it. A frozen struct is typed by its name alone.
pub fn type_of(ctx: &Context, value: &PayloadValue) -> Result<TypeHandle> {
    let types = |values: &[ParamKey]| values.iter().map(|value| value.ty(ctx)).collect();
    Ok(match value {
        PayloadValue::Tuple(values) => MetaTupleType::get(ctx, types(values)).into(),
        PayloadValue::List(values) => MetaListType::get(ctx, types(values)).into(),
        PayloadValue::Struct { name, .. } => StructType::get(ctx, name.clone(), Vec::new()).into(),
        PayloadValue::Variant { alternatives, .. } => {
            VariantType::get(ctx, alternatives.clone()).into()
        }
        // A function symbol does not carry its signature.
        PayloadValue::Pointer { .. }
        | PayloadValue::StoreToMem(_)
        | PayloadValue::FuncSymbol { .. }
        | PayloadValue::RemovedArg => InferType::get(ctx).into(),
        PayloadValue::Type(_) => TypeType::get(ctx).into(),
        PayloadValue::Trait(traits) => {
            MetaType::get(ctx, TraitType::get(ctx, traits.clone()).into()).into()
        }
        PayloadValue::PopArray { element, elements } => {
            let size = ArraySizeSlot::Known(elements.len() as u64);
            ArrayType::get(ctx, size, *element).into()
        }
        // The value holds its parameters as declared, and its type owns them
        // by position.
        PayloadValue::Generator { ty, .. } => match generator::signature_of(ctx, *ty) {
            Some(signature) => generator::generator_type(ctx, signature),
            None => return input_err_noloc!("`{}` is no generator type", ty.disp(ctx)),
        },
    })
}

/// The integer literal whose decimal digits are `digits`.
pub fn int_literal(digits: &str) -> Result<IntLiteral> {
    IntLiteral::parse_radix(digits, 10).map_or_else(
        || input_err_noloc!("`{digits}` is no decimal integer literal"),
        Ok,
    )
}

/// The float literal whose exact text is `text`.
pub fn float_literal(text: &str) -> Result<FloatLiteral> {
    FloatLiteral::parse_exact(text).map_or_else(
        || input_err_noloc!("`{text}` is no exact float literal"),
        Ok,
    )
}

/// The constant `key` of an elaborated parameter, typed by its value alone
/// ([`type_of`]).
///
/// It may hold a closed application unevaluated, as the arguments of a
/// function symbol do. `None` for one that still names a parameter, an
/// expression among them.
pub fn elaborated_constant(ctx: &Context, key: ParamKey) -> Option<ParamKey> {
    nested_key(ctx, key).filter(|key| !is_symbolic(ctx, *key, true))
}

/// The attribute an instance binds a parameter to when its argument is `key`.
///
/// An expression is itself, and so is a constant whose declared type is closed,
/// as upstream binds a parameter to the typed attribute itself (`Writable :
/// type_of(AnyType)`). Any other constant is typed by its value alone.
/// `None` for a constant that still names a parameter.
pub fn elaborated_argument(ctx: &Context, key: ParamKey) -> Option<ParamKey> {
    let Some(value) = key.value(ctx) else {
        return Some(key);
    };
    if matches!(value, PayloadValue::Type(_)) || types_parametric(ctx, key.ty(ctx)) {
        return elaborated_constant(ctx, key);
    }
    (!is_symbolic(ctx, key, true)).then_some(key)
}

/// The constant `value`, typed by [`type_of`]. One that names a parameter
/// is refused, since a constant has none anywhere below it.
pub fn constant_of(
    ctx: &Context,
    value: PayloadValue,
) -> std::result::Result<ParamKey, ParamError> {
    let key = nested(ctx, value)?;
    if is_symbolic(ctx, key, false) {
        return Err(ParamError::NotConstant(spelled_constant(ctx, key)));
    }
    Ok(key)
}

/// The constant an aggregate, a variant, or frozen memory holds for `value`,
/// typed by [`type_of`].
pub fn nested(ctx: &Context, value: PayloadValue) -> std::result::Result<ParamKey, ParamError> {
    let ty = type_of(ctx, &value).map_err(|error| ParamError::Unsupported(error.to_string()))?;
    Ok(constant(ctx, ty, value))
}

/// The constant `key` typed by its value alone ([`constant_of`]).
///
/// # Errors
///
/// An expression, and a constant that names a parameter.
pub fn self_typed(ctx: &Context, key: ParamKey) -> std::result::Result<ParamKey, ParamError> {
    if let Some(owned) = key.owned(ctx) {
        return Ok(owned);
    }
    match key.value(ctx) {
        Some(value) => constant_of(ctx, value.clone()),
        None => Err(ParamError::NotConstant(spelled_param(ctx, key))),
    }
}

/// The constant `key` as an aggregate holds it ([`nested`]). `None` for a key
/// that is no constant.
pub fn nested_key(ctx: &Context, key: ParamKey) -> Option<ParamKey> {
    key.owned(ctx)
        .or_else(|| nested(ctx, key.value(ctx)?.clone()).ok())
}

/// The type `ty` as a list of types holds it ([`nested`]), closed or not.
pub fn nested_type(ctx: &Context, ty: TypeHandle) -> ParamKey {
    constant(ctx, TypeType::get(ctx).into(), PayloadValue::Type(ty))
}

/// Whether the constant `key` names a parameter, as any expression does; of an
/// elaborated value when `keyed`
/// ([`is_elaborated_parametric`](crate::kgen::utils::is_elaborated_parametric)).
pub fn is_symbolic(ctx: &Context, key: ParamKey, keyed: bool) -> bool {
    let Some(value) = key.value(ctx) else {
        return !key.is_constant(ctx);
    };
    let own = match value {
        PayloadValue::Type(ty) => parametric_in(ctx, *ty, keyed),
        PayloadValue::PopArray { element, .. } => parametric_in(ctx, *element, keyed),
        PayloadValue::Variant { alternatives, .. } => {
            alternatives.iter().any(|ty| parametric_in(ctx, *ty, keyed))
        }
        PayloadValue::FuncSymbol { arguments, .. } => arguments
            .iter()
            .any(|argument| is_parametric_argument(ctx, argument, keyed)),
        _ => false,
    };
    own || (value.held().into_iter()).any(|key| is_symbolic(ctx, key, keyed))
}

/// The constant `key` as a diagnostic spells its value.
pub fn spelled_constant(ctx: &Context, key: ParamKey) -> String {
    source(ctx, Held(key)).to_string()
}

/// The value of a literal of the type `ty`: the struct of no field, whose
/// number or text its type holds. `None` for any other type, and for one whose
/// `value` is an expression.
pub fn literal_of_type(ctx: &Context, ty: TypeHandle) -> Option<ParamKey> {
    let (kind, slot) = domain::literal_slot(ctx, ty)?;
    let item = match kind {
        LiteralKind::Int => LangItem::IntLiteral,
        LiteralKind::Float => LangItem::FloatLiteral,
        LiteralKind::String => LangItem::StringLiteral,
    };
    slot.is_constant(ctx).then(|| literal(ctx, item, ty))
}

/// The constant `value` of the type `ty`.
pub fn constant(ctx: &Context, ty: TypeHandle, value: PayloadValue) -> ParamKey {
    let node = PayloadNode::Constant(value);
    ParamNodeAttr::get(ctx, ty, node)
}

/// The value of an origin parameter of the type `ty` bound to `origin`: the
/// origin at a `!lit.origin<m>` or a set's, and otherwise the fieldless
/// `Origin` whose type holds it.
pub fn origin_value(ctx: &Context, origin: ParamKey, ty: TypeHandle) -> ParamKey {
    let ty = domain::value_type(ctx, ty);
    let Some(applied) = dyn_cast::<StructType>(ctx, ty).map(|held| held.clone()) else {
        return cast_to(ctx, origin, ty);
    };
    let args = (applied.args.iter())
        .map(|argument| match argument {
            PayloadTyArg::Origin(_) => argument.with_origin(ctx, origin),
            argument => argument.clone(),
        })
        .collect();
    let name = applied.symbol.clone();
    let ty = StructType::get(ctx, applied.symbol, args).into();
    let fields = Vec::new();
    constant(ctx, ty, PayloadValue::Struct { name, fields })
}

/// The origin the type of the `Origin` value `value` holds.
pub(super) fn held_origin(ctx: &Context, value: ParamKey) -> Option<ParamKey> {
    let Some(PayloadValue::Struct { name, fields }) = value.value(ctx) else {
        return None;
    };
    let held = dyn_cast::<StructType>(ctx, value.ty(ctx))?;
    (fields.is_empty() && *name == LangItem::Origin.linked())
        .then(|| held.args.iter().find_map(PayloadTyArg::as_origin))
        .flatten()
}

/// The constant `value` at the type `ty`. A `!kgen.simd` storage holds its
/// vector's constants, a `!kgen.dtype` a dtype, and a builtin `ui8` its
/// lane. Any other type leaves the value typed by itself.
///
/// # Errors
///
/// As [`self_typed`].
pub fn typed_constant(
    ctx: &Context,
    value: ParamKey,
    ty: TypeHandle,
) -> std::result::Result<ParamKey, ParamError> {
    let byte = || dyn_cast::<IntegerType>(ctx, ty).is_some_and(|ty| ty.width() == 8);
    let holds = domain::storage(ctx, ty).is_some() || isa::<DTypeType>(ctx, ty) || byte();
    if holds && !is_symbolic(ctx, value, false) {
        return Ok(value.retyped(ctx, ty));
    }
    self_typed(ctx, value)
}

/// Whether the type `ty` of a parameter is parametric, a type a compile-time
/// aggregate's holds among them.
fn types_parametric(ctx: &Context, ty: TypeHandle) -> bool {
    let any = |held: &[TypeHandle]| held.iter().any(|ty| types_parametric(ctx, *ty));
    if let Some(held) = dyn_cast::<MetaTupleType>(ctx, ty) {
        any(&held.0)
    } else if let Some(held) = dyn_cast::<MetaListType>(ctx, ty) {
        any(&held.0)
    } else {
        is_parametric(ctx, ty)
    }
}

/// The struct of no field a literal of the library struct `item` is, of its type
/// `ty`.
fn literal(ctx: &Context, item: LangItem, ty: TypeHandle) -> ParamKey {
    let name = item.linked().to_string();
    let fields = Vec::new();
    constant(ctx, ty, PayloadValue::Struct { name, fields })
}
