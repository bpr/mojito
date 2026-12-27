//! The constant payload: one [`PayloadValue`] form per [`CtValue`] form,
//! each documented with the upstream attribute it stands for.
//!
//! A value is held inline rather than uniqued: the constant node holding it
//! is itself uniqued, so equal constants already share one key. Recursion
//! goes through `Vec`, as Pliron prints no `Box`; a form Rust spells with a
//! `Box` or an `Option<Box>` checks its arity on export.

use core::fmt;

use pliron::builtin::types::IntegerType;
use pliron::context::Context;
use pliron::derive::{CloneIntoContext, StableHash, format};
use pliron::input_err_noloc;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_common::literal::{FloatLiteral, IntLiteral};
use mojito_types::ct::{CtLane, CtValue, FuncSymbolRef, GeneratorValue, KgenTarget};
use mojito_types::param_expr::ParamError;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{GeneratorTy, Ty, TyKind, canonical_simd_ty, is_nominal_instance};

use super::{ParamKey, ParamPayload, PayloadNode, domain, export_key, generator, import_key};
use crate::display::source;
use crate::kgen::types::{DTypeType, DeferredType, StringType, TargetType, TypeType, VariantType};
use crate::kgen::utils::{is_parametric, is_parametric_argument, parametric_in};
use crate::lit::types::{MetaType, StructType, TraitType};
use crate::mojito::{
    IndexType, InferType, MetaDictEntry, MetaDictType, MetaListType, MetaSetType, MetaTupleType,
};
use crate::pop::types::{ArraySizeSlot, ArrayType, FloatLiteralType, IntLiteralType};
use crate::types::{
    ExportContext, PayloadDtype, PayloadTyArg, dyn_cast, export_ty_args, export_type,
    import_ty_args, import_type, isa,
};

/// A closed compile-time value.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadValue {
    /// A machine `Int`: `#kgen.int` over `!pop.scalar<index>` storage.
    Int(i64),
    /// A machine `UInt`.
    UInt(u64),
    /// An MLIR `index` integer attribute (`3 : index`).
    Index(i64),
    /// The bits of a machine `Float64`.
    Float(u64),
    /// An unmaterialized integer literal, in decimal.
    IntLiteral(String),
    /// An unmaterialized float literal, in its exact spelling.
    FloatLiteral(String),
    /// A `Bool`.
    Bool(bool),
    /// `#kgen.none`.
    None,
    /// A `String` value.
    Str(String),
    /// A compile-time tuple.
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    Tuple(Vec<Self>),
    /// A compile-time list.
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    List(Vec<Self>),
    /// A compile-time dictionary display, with its explicit type if any.
    #[format("`<` opt($spelling) `; [` vec($entries, CharSpace(`,`)) `]>`")]
    Dict {
        spelling: Option<TypeHandle>,
        entries: Vec<PayloadEntry>,
    },
    /// A compile-time set display, with its explicit type if any.
    #[format("`<` opt($spelling) `; [` vec($elements, CharSpace(`,`)) `]>`")]
    Set {
        spelling: Option<TypeHandle>,
        elements: Vec<Self>,
    },
    /// `#kgen.dtype.constant`.
    Dtype(PayloadDtype),
    /// A `SIMD` constant: `#pop.simd` over its lanes.
    #[format("`<` $dtype ` [` vec($lanes, CharSpace(`,`)) `]>`")]
    Simd {
        dtype: PayloadDtype,
        lanes: Vec<PayloadLane>,
    },
    /// A frozen struct instance: `#kgen.struct` over its fields.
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
        payload: Vec<Self>,
    },
    /// Frozen compile-time memory and a pointer's element offset into it.
    #[format("`<` $memory `, ` $offset `>`")]
    Pointer { memory: PayloadMemory, offset: i64 },
    /// `#interp.store_to_mem`: the referent, exactly one element.
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    StoreToMem(Vec<Self>),
    /// `#kgen.type`.
    Type(TypeHandle),
    /// A trait or a `&` composition of traits (`!lit.trait`).
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    Trait(Vec<String>),
    /// `#kgen.string`.
    KgenString(String),
    /// `#pop.int_literal`, in decimal.
    PopIntLiteral(String),
    /// `#pop.float_literal`, in its exact spelling.
    PopFloatLiteral(String),
    /// An untyped MLIR attribute, as its text.
    MlirAttr(String),
    /// `#kgen.target`.
    KgenTarget(PayloadTarget),
    /// `#pop.array`.
    #[format("`<` $element ` [` vec($elements, CharSpace(`,`)) `]>`")]
    PopArray {
        element: TypeHandle,
        elements: Vec<Self>,
    },
    /// `#kgen.gen<body> : !kgen.generator<…>`: the parameters live in the
    /// generator type, as upstream's do. The type is built over the
    /// value's parameters as they are, not re-owned as `Ty::generator`
    /// owns them, so its binders are the ones the body names.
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
    /// The elements a compile-time collection read sees, in order, as
    /// [`CtValue::comptime_iteration_elements`] gives them: a list's or a
    /// set's elements, a dictionary's keys, a pack's elements, and those a
    /// frozen bundled collection holds. `None` for any other value.
    pub fn iteration_elements(&self) -> Option<Vec<&Self>> {
        match self {
            Self::Tuple(values)
            | Self::List(values)
            | Self::Set {
                elements: values, ..
            } => Some(values.iter().collect()),
            Self::Dict { entries, .. } => Some(entries.iter().map(|entry| &entry.key).collect()),
            _ => self.frozen_elements(),
        }
    }

    /// The field `wanted` of a frozen struct instance.
    pub fn field(&self, wanted: &str) -> Option<&Self> {
        match self {
            Self::Struct { fields, .. } => fields
                .iter()
                .find(|field| field.name == wanted)
                .map(|field| &field.value),
            _ => None,
        }
    }

    /// The truth of a `Bool` or a one-lane `bool` vector, as upstream's
    /// `SIMDAttr::getAsBool` reads one.
    pub const fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            Self::Simd { dtype, lanes } if matches!(dtype.0, Dtype::Bool) => match lanes.as_slice()
            {
                [PayloadLane::Bool(value)] => Some(*value),
                _ => None,
            },
            _ => None,
        }
    }

    /// The dtype and lanes of a constant of a lane type: a vector's own, or
    /// the one lane of a host `Int`, `UInt`, `index`, `Float64`, or `Bool`.
    pub fn lanes(&self) -> Option<(Dtype, Vec<CtLane>)> {
        let (dtype, lane) = match self {
            Self::Simd { dtype, lanes } => {
                return Some((dtype.0, lanes.iter().map(PayloadLane::lane).collect()));
            }
            Self::Int(value) | Self::Index(value) => (Dtype::Int, CtLane::Int((*value).into())),
            Self::UInt(value) => (Dtype::UInt, CtLane::Int((*value).into())),
            Self::Float(bits) => (Dtype::Float64, CtLane::Float(*bits)),
            Self::Bool(value) => (Dtype::Bool, CtLane::Bool(*value)),
            _ => return None,
        };
        Some((dtype, vec![lane]))
    }

    /// Whether this is a constant an op's fold reads: a built-in scalar or
    /// literal, a vector, or a struct or `!pop.array` constant of scalars and
    /// vectors.
    pub fn is_folded(&self) -> bool {
        match self {
            Self::IntLiteral(_) | Self::FloatLiteral(_) => true,
            Self::Index(_) => false,
            value => value.is_folded_part(),
        }
    }

    /// Whether an aggregate a fold reads may hold this value.
    fn is_folded_part(&self) -> bool {
        match self {
            Self::Int(_) | Self::UInt(_) | Self::Index(_) | Self::Float(_) | Self::Bool(_) => true,
            Self::Simd { lanes, .. } => !lanes.is_empty(),
            Self::Struct { fields, .. } => fields.iter().all(|field| field.value.is_folded_part()),
            Self::PopArray { elements, .. } => elements.iter().all(Self::is_folded_part),
            _ => false,
        }
    }

    /// Visit each function symbol this value holds: itself, or a leaf of an
    /// aggregate, a variant's payload, or frozen memory.
    ///
    /// # Errors
    ///
    /// The first error `visit` raises.
    pub fn visit_func_symbols_mut<E>(
        &mut self,
        visit: &mut impl FnMut(&mut String, &mut Vec<PayloadTyArg>) -> std::result::Result<(), E>,
    ) -> std::result::Result<(), E> {
        match self {
            Self::FuncSymbol { symbol, arguments } => visit(symbol, arguments),
            Self::Struct { fields, .. } => fields
                .iter_mut()
                .try_for_each(|field| field.value.visit_func_symbols_mut(visit)),
            Self::Tuple(values)
            | Self::List(values)
            | Self::PopArray {
                elements: values, ..
            }
            | Self::Variant {
                payload: values, ..
            }
            | Self::StoreToMem(values) => values
                .iter_mut()
                .try_for_each(|value| value.visit_func_symbols_mut(visit)),
            Self::Pointer {
                memory: PayloadMemory::Slots(cells),
                ..
            } => cells.iter_mut().try_for_each(|cell| match cell {
                PayloadCell::Written(value) => value.visit_func_symbols_mut(visit),
                PayloadCell::Empty => Ok(()),
            }),
            _ => Ok(()),
        }
    }

    /// The function symbols this value holds, in the order
    /// [`Self::visit_func_symbols_mut`] visits them.
    pub fn func_symbols(&self) -> Vec<&str> {
        match self {
            Self::FuncSymbol { symbol, .. } => vec![symbol],
            _ => self
                .held()
                .into_iter()
                .flat_map(Self::func_symbols)
                .collect(),
        }
    }

    /// Whether `declared` holds of every struct instance this value names,
    /// itself or below it.
    pub fn all_structs(&self, declared: &impl Fn(&str) -> bool) -> bool {
        let named = match self {
            Self::Struct { name, .. } => declared(name),
            _ => true,
        };
        named
            && self
                .held()
                .into_iter()
                .all(|value| value.all_structs(declared))
    }

    /// The lanes of the closed `pop.simd_shuffle` mask this value is, by the
    /// rule of [`LaneMask::attribute_lanes`](mojito_types::types::LaneMask::attribute_lanes):
    /// a `#pop.array` of `index` elements, each a single-field struct lowered
    /// to its field. `None` when an element lowers to no `index`.
    pub fn mask_lanes(&self) -> Option<Vec<usize>> {
        fn lane(element: &PayloadValue) -> Option<usize> {
            match element {
                PayloadValue::Index(lane) => usize::try_from(*lane).ok(),
                PayloadValue::Struct { fields, .. } => match fields.as_slice() {
                    [field] => lane(&field.value),
                    _ => None,
                },
                _ => None,
            }
        }
        match self {
            Self::PopArray { elements, .. } => elements.iter().map(lane).collect(),
            _ => None,
        }
    }

    /// The values directly below this one: an aggregate's elements, a
    /// variant's payload, or the written cells of frozen memory.
    fn held(&self) -> Vec<&Self> {
        match self {
            Self::Struct { fields, .. } => fields.iter().map(|field| &field.value).collect(),
            Self::Tuple(values)
            | Self::List(values)
            | Self::PopArray {
                elements: values, ..
            }
            | Self::Variant {
                payload: values, ..
            }
            | Self::StoreToMem(values) => values.iter().collect(),
            Self::Pointer {
                memory: PayloadMemory::Slots(cells),
                ..
            } => cells.iter().filter_map(PayloadCell::written).collect(),
            _ => Vec::new(),
        }
    }

    /// The elements of a frozen `Array`, `List`, `Set`, or `Dict` (its
    /// entries' keys), in insertion order; `None` for one whose storage is
    /// not fully initialized.
    fn frozen_elements(&self) -> Option<Vec<&Self>> {
        let Self::Struct { name, .. } = self else {
            return None;
        };
        let is = |item: LangItem| is_nominal_instance(name, item.linked());
        if is(LangItem::Array) {
            match self.field("_array")? {
                Self::PopArray { elements, .. } => Some(elements.iter().collect()),
                _ => None,
            }
        } else if is(LangItem::List) {
            let Self::Int(len) = self.field("_len")? else {
                return None;
            };
            if *len == 0 {
                return Some(Vec::new());
            }
            let pointer = self.field("_storage")?.field("_alloc")?.field("_ptr")?;
            let Self::Pointer {
                memory: PayloadMemory::Slots(cells),
                offset,
            } = pointer
            else {
                return None;
            };
            let start = usize::try_from(*offset).ok()?;
            let end = start.checked_add(usize::try_from(*len).ok()?)?;
            cells
                .get(start..end)?
                .iter()
                .map(PayloadCell::written)
                .collect()
        } else if is(LangItem::Set) {
            self.field("items")?.frozen_elements()
        } else if is(LangItem::Dict) {
            let entries = self.field("entries")?.frozen_elements()?;
            entries
                .into_iter()
                .map(|entry| entry.field("key"))
                .collect()
        } else {
            None
        }
    }
}

/// One dictionary entry.
#[format("$key `: ` $value")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadEntry {
    pub key: PayloadValue,
    pub value: PayloadValue,
}

/// One frozen struct field.
#[format("$name `: ` $value")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadValueField {
    pub name: String,
    pub value: PayloadValue,
}

/// One SIMD lane ([`CtLane`]).
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadLane {
    Int(Wide),
    /// The bits of the lane's `Float64`.
    Float(u64),
    Bool(bool),
}

impl PayloadLane {
    pub const fn import(lane: &CtLane) -> Self {
        match lane {
            CtLane::Int(value) => Self::Int(Wide(*value)),
            CtLane::Float(bits) => Self::Float(*bits),
            CtLane::Bool(value) => Self::Bool(*value),
        }
    }

    pub const fn lane(&self) -> CtLane {
        match self {
            Self::Int(value) => CtLane::Int(value.0),
            Self::Float(bits) => CtLane::Float(*bits),
            Self::Bool(value) => CtLane::Bool(*value),
        }
    }
}

/// An `i128` lane, printed as a quoted decimal, as Pliron parses no
/// `i128`.
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy)]
pub struct Wide(pub i128);

impl pliron::printable::Printable for Wide {
    fn fmt(
        &self,
        ctx: &Context,
        state: &pliron::printable::State,
        f: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        self.0.to_string().fmt(ctx, state, f)
    }
}

impl pliron::parsable::Parsable for Wide {
    type Arg = ();
    type Parsed = Self;

    fn parse<'a>(
        state_stream: &mut pliron::parsable::StateStream<'a>,
        (): Self::Arg,
    ) -> pliron::parsable::ParseResult<'a, Self> {
        use pliron::parsable::{IntoParseResult, StreamLocation};
        let loc = state_stream.loc();
        let (digits, _) = String::parse(state_stream, ())?;
        match digits.parse() {
            Ok(value) => Ok(Self(value)).into_parse_result(),
            Err(_) => pliron::input_err!(loc, "`{digits}` is no 128-bit lane").into_parse_result(),
        }
    }
}

pliron::impl_stable_hash_for_hash!(Wide);
pliron::impl_clone_into_context_for_clone!(Wide);

/// The memory of a frozen pointer: dangling, or one cell per slot.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadMemory {
    Dangling,
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    Slots(Vec<PayloadCell>),
}

/// One slot of frozen memory: written, or never written or moved out.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadCell {
    Written(PayloadValue),
    Empty,
}

impl PayloadCell {
    /// The value the slot holds.
    pub const fn written(&self) -> Option<&PayloadValue> {
        match self {
            Self::Written(value) => Some(value),
            Self::Empty => None,
        }
    }
}

/// A compilation target's fields ([`KgenTarget`]).
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadTarget {
    pub triple: String,
    pub stdlib_plugin: String,
    pub arch: String,
    pub features: String,
    pub data_layout: String,
    pub index_bit_width: i64,
    pub simd_bit_width: i64,
}

impl PayloadTarget {
    pub fn import(target: &KgenTarget) -> Self {
        Self {
            triple: target.triple.clone(),
            stdlib_plugin: target.stdlib_plugin.clone(),
            arch: target.arch.clone(),
            features: target.features.clone(),
            data_layout: target.data_layout.clone(),
            index_bit_width: target.index_bit_width,
            simd_bit_width: target.simd_bit_width,
        }
    }

    pub fn target(&self) -> KgenTarget {
        KgenTarget {
            triple: self.triple.clone(),
            stdlib_plugin: self.stdlib_plugin.clone(),
            arch: self.arch.clone(),
            features: self.features.clone(),
            data_layout: self.data_layout.clone(),
            index_bit_width: self.index_bit_width,
            simd_bit_width: self.simd_bit_width,
        }
    }
}

/// Save `value` as its payload in `ctx`.
pub fn import_value(ctx: &Context, value: &CtValue) -> Result<PayloadValue> {
    let list = |values: &[CtValue]| {
        values
            .iter()
            .map(|value| import_value(ctx, value))
            .collect::<Result<Vec<_>>>()
    };
    let spelling = |ty: &Option<mojito_types::types::Ty>| {
        ty.as_ref().map(|ty| import_type(ctx, ty)).transpose()
    };
    Ok(match value {
        CtValue::Int(value) => PayloadValue::Int(*value),
        CtValue::UInt(value) => PayloadValue::UInt(*value),
        CtValue::Index(value) => PayloadValue::Index(*value),
        CtValue::Float(bits) => PayloadValue::Float(*bits),
        CtValue::IntLiteral(literal) => PayloadValue::IntLiteral(literal.to_string()),
        CtValue::FloatLiteral(literal) => PayloadValue::FloatLiteral(literal.to_string()),
        CtValue::Bool(value) => PayloadValue::Bool(*value),
        CtValue::None => PayloadValue::None,
        CtValue::Str(text) => PayloadValue::Str(text.clone()),
        CtValue::Tuple(values) => PayloadValue::Tuple(list(values)?),
        CtValue::List(values) => PayloadValue::List(list(values)?),
        CtValue::Dict {
            spelling: ty,
            entries,
        } => PayloadValue::Dict {
            spelling: spelling(ty)?,
            entries: entries
                .iter()
                .map(|(key, value)| {
                    Ok(PayloadEntry {
                        key: import_value(ctx, key)?,
                        value: import_value(ctx, value)?,
                    })
                })
                .collect::<Result<_>>()?,
        },
        CtValue::Set {
            spelling: ty,
            elements,
        } => PayloadValue::Set {
            spelling: spelling(ty)?,
            elements: list(elements)?,
        },
        CtValue::Dtype(dtype) => PayloadValue::Dtype(PayloadDtype(*dtype)),
        CtValue::Simd { dtype, lanes } => PayloadValue::Simd {
            dtype: PayloadDtype(*dtype),
            lanes: lanes.iter().map(PayloadLane::import).collect(),
        },
        CtValue::Struct { name, fields } => PayloadValue::Struct {
            name: name.as_str().to_string(),
            fields: fields
                .iter()
                .map(|(name, value)| {
                    Ok(PayloadValueField {
                        name: name.clone(),
                        value: import_value(ctx, value)?,
                    })
                })
                .collect::<Result<_>>()?,
        },
        CtValue::Variant {
            alternatives,
            index,
            payload,
        } => PayloadValue::Variant {
            alternatives: alternatives
                .iter()
                .map(|ty| import_type(ctx, ty))
                .collect::<Result<_>>()?,
            index: *index as u64,
            payload: payload
                .iter()
                .map(|value| import_value(ctx, value))
                .collect::<Result<_>>()?,
        },
        CtValue::Pointer { memory, offset } => PayloadValue::Pointer {
            memory: match memory {
                None => PayloadMemory::Dangling,
                Some(slots) => PayloadMemory::Slots(
                    slots
                        .iter()
                        .map(|slot| {
                            slot.as_ref().map_or(Ok(PayloadCell::Empty), |value| {
                                import_value(ctx, value).map(PayloadCell::Written)
                            })
                        })
                        .collect::<Result<_>>()?,
                ),
            },
            offset: *offset,
        },
        CtValue::StoreToMem(referent) => {
            PayloadValue::StoreToMem(vec![import_value(ctx, referent)?])
        }
        CtValue::Type(ty) => PayloadValue::Type(import_type(ctx, ty)?),
        CtValue::Trait(traits) => PayloadValue::Trait(traits.clone()),
        CtValue::KgenString(text) => PayloadValue::KgenString(text.clone()),
        CtValue::PopIntLiteral(literal) => PayloadValue::PopIntLiteral(literal.to_string()),
        CtValue::PopFloatLiteral(literal) => PayloadValue::PopFloatLiteral(literal.to_string()),
        CtValue::MlirAttr(text) => PayloadValue::MlirAttr(text.clone()),
        CtValue::KgenTarget(target) => PayloadValue::KgenTarget(PayloadTarget::import(target)),
        CtValue::PopArray { element, elements } => PayloadValue::PopArray {
            element: import_type(ctx, element)?,
            elements: list(elements)?,
        },
        CtValue::Generator(generator) => {
            let ty = TyKind::Generator(Box::new(GeneratorTy {
                params: generator.params.clone(),
                result: generator.result(),
            }));
            PayloadValue::Generator {
                ty: import_type(ctx, &ty.into())?,
                body: import_key(ctx, &generator.body)?,
            }
        }
        CtValue::FuncSymbol(reference) => PayloadValue::FuncSymbol {
            symbol: reference.symbol.as_str().to_string(),
            arguments: import_ty_args(ctx, &reference.arguments)?,
        },
        CtValue::RemovedArg => PayloadValue::RemovedArg,
    })
}

/// The value `value` holds, its expressions rebuilt into `params`.
pub fn export_value(
    ctx: &Context,
    params: &ExportContext,
    value: &PayloadValue,
) -> Result<CtValue> {
    let list = |values: &[PayloadValue]| {
        values
            .iter()
            .map(|value| export_value(ctx, params, value))
            .collect::<Result<Vec<_>>>()
    };
    let ty = |handle: TypeHandle| export_type(ctx, params, handle);
    let spelling = |handle: &Option<TypeHandle>| handle.map(ty).transpose();
    Ok(match value {
        PayloadValue::Int(value) => CtValue::Int(*value),
        PayloadValue::UInt(value) => CtValue::UInt(*value),
        PayloadValue::Index(value) => CtValue::Index(*value),
        PayloadValue::Float(bits) => CtValue::Float(*bits),
        PayloadValue::IntLiteral(digits) => CtValue::IntLiteral(int_literal(digits)?),
        PayloadValue::FloatLiteral(text) => CtValue::FloatLiteral(float_literal(text)?),
        PayloadValue::Bool(value) => CtValue::Bool(*value),
        PayloadValue::None => CtValue::None,
        PayloadValue::Str(text) => CtValue::Str(text.clone()),
        PayloadValue::Tuple(values) => CtValue::Tuple(list(values)?),
        PayloadValue::List(values) => CtValue::List(list(values)?),
        PayloadValue::Dict {
            spelling: handle,
            entries,
        } => CtValue::Dict {
            spelling: spelling(handle)?,
            entries: entries
                .iter()
                .map(|entry| {
                    Ok((
                        export_value(ctx, params, &entry.key)?,
                        export_value(ctx, params, &entry.value)?,
                    ))
                })
                .collect::<Result<_>>()?,
        },
        PayloadValue::Set {
            spelling: handle,
            elements,
        } => CtValue::Set {
            spelling: spelling(handle)?,
            elements: list(elements)?,
        },
        PayloadValue::Dtype(dtype) => CtValue::Dtype(dtype.0),
        PayloadValue::Simd { dtype, lanes } => CtValue::Simd {
            dtype: dtype.0,
            lanes: lanes.iter().map(PayloadLane::lane).collect(),
        },
        PayloadValue::Struct { name, fields } => CtValue::Struct {
            name: SymbolRef::new(name.as_str()),
            fields: fields
                .iter()
                .map(|field| Ok((field.name.clone(), export_value(ctx, params, &field.value)?)))
                .collect::<Result<_>>()?,
        },
        PayloadValue::Variant {
            alternatives,
            index,
            payload,
        } => CtValue::Variant {
            alternatives: alternatives
                .iter()
                .map(|handle| ty(*handle))
                .collect::<Result<_>>()?,
            index: match usize::try_from(*index) {
                Ok(index) => index,
                Err(_) => return input_err_noloc!("variant index {index} is beyond usize"),
            },
            payload: match payload.as_slice() {
                [] => None,
                [value] => Some(Box::new(export_value(ctx, params, value)?)),
                _ => return input_err_noloc!("a variant holds at most one payload"),
            },
        },
        PayloadValue::Pointer { memory, offset } => CtValue::Pointer {
            memory: match memory {
                PayloadMemory::Dangling => None,
                PayloadMemory::Slots(cells) => Some(
                    cells
                        .iter()
                        .map(|cell| match cell {
                            PayloadCell::Written(value) => {
                                export_value(ctx, params, value).map(Some)
                            }
                            PayloadCell::Empty => Ok(None),
                        })
                        .collect::<Result<_>>()?,
                ),
            },
            offset: *offset,
        },
        PayloadValue::StoreToMem(referent) => match referent.as_slice() {
            [referent] => CtValue::StoreToMem(Box::new(export_value(ctx, params, referent)?)),
            _ => return input_err_noloc!("a stored reference holds exactly one referent"),
        },
        PayloadValue::Type(handle) => CtValue::Type(ty(*handle)?),
        PayloadValue::Trait(traits) => CtValue::Trait(traits.clone()),
        PayloadValue::KgenString(text) => CtValue::KgenString(text.clone()),
        PayloadValue::PopIntLiteral(digits) => CtValue::PopIntLiteral(int_literal(digits)?),
        PayloadValue::PopFloatLiteral(text) => CtValue::PopFloatLiteral(float_literal(text)?),
        PayloadValue::MlirAttr(text) => CtValue::MlirAttr(text.clone()),
        PayloadValue::KgenTarget(target) => CtValue::KgenTarget(Box::new(target.target())),
        PayloadValue::PopArray { element, elements } => CtValue::PopArray {
            element: ty(*element)?,
            elements: list(elements)?,
        },
        PayloadValue::Generator { ty: handle, body } => {
            let generator = ty(*handle)?;
            let Some(generator) = generator.as_generator() else {
                return input_err_noloc!(
                    "a generator constant's type `{generator}` is no generator"
                );
            };
            CtValue::Generator(Box::new(GeneratorValue {
                params: generator.params.clone(),
                body: export_key(ctx, params, *body)?,
            }))
        }
        PayloadValue::FuncSymbol { symbol, arguments } => CtValue::FuncSymbol(FuncSymbolRef {
            symbol: SymbolRef::new(symbol.as_str()),
            arguments: export_ty_args(ctx, params, arguments)?,
        }),
        PayloadValue::RemovedArg => CtValue::RemovedArg,
    })
}

/// The type of `value`, as
/// [`MetaTy::of_value`](mojito_types::param_expr::MetaTy::of_value) reads it
/// off a constant. A frozen struct is typed by its name alone.
pub fn type_of(ctx: &Context, value: &PayloadValue) -> Result<TypeHandle> {
    let types = |values: &[PayloadValue]| {
        values
            .iter()
            .map(|value| type_of(ctx, value))
            .collect::<Result<Vec<_>>>()
    };
    let closed = |ty: Ty| import_type(ctx, &ty);
    let literal = |item: LangItem, slot: PayloadValue| -> Result<TypeHandle> {
        let slot = constant(ctx, type_of(ctx, &slot)?, slot);
        let symbol = item.linked().to_string();
        Ok(StructType::get(ctx, symbol, vec![PayloadTyArg::Val(slot)]).into())
    };
    Ok(match value {
        PayloadValue::Int(_) => closed(Ty::int())?,
        PayloadValue::UInt(_) => closed(Ty::uint())?,
        PayloadValue::Index(_) => IndexType::get(ctx).into(),
        PayloadValue::Float(_) => closed(Ty::float64())?,
        PayloadValue::IntLiteral(digits) => literal(
            LangItem::IntLiteral,
            PayloadValue::PopIntLiteral(digits.clone()),
        )?,
        PayloadValue::FloatLiteral(text) => literal(
            LangItem::FloatLiteral,
            PayloadValue::PopFloatLiteral(text.clone()),
        )?,
        PayloadValue::Str(text) => literal(
            LangItem::StringLiteral,
            PayloadValue::KgenString(text.clone()),
        )?,
        PayloadValue::Bool(_) => closed(Ty::bool())?,
        PayloadValue::None => closed(Ty::none())?,
        PayloadValue::Tuple(values) => MetaTupleType::get(ctx, types(values)?).into(),
        PayloadValue::List(values) => MetaListType::get(ctx, types(values)?).into(),
        PayloadValue::Set { elements, .. } => MetaSetType::get(ctx, types(elements)?).into(),
        PayloadValue::Dict { entries, .. } => {
            let entries = entries
                .iter()
                .map(|entry| {
                    Ok(MetaDictEntry {
                        key: type_of(ctx, &entry.key)?,
                        value: type_of(ctx, &entry.value)?,
                    })
                })
                .collect::<Result<_>>()?;
            MetaDictType::get(ctx, entries).into()
        }
        PayloadValue::Dtype(_) => DTypeType::get(ctx).into(),
        PayloadValue::Simd { dtype, lanes } => {
            closed(canonical_simd_ty(dtype.0, lanes.len() as i64))?
        }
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
        PayloadValue::KgenString(_) => StringType::get(ctx).into(),
        PayloadValue::PopIntLiteral(_) => IntLiteralType::get(ctx).into(),
        PayloadValue::PopFloatLiteral(_) => FloatLiteralType::get(ctx).into(),
        PayloadValue::MlirAttr(_) => DeferredType::get(ctx).into(),
        PayloadValue::KgenTarget(_) => TargetType::get(ctx).into(),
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

/// The constant `value` of an elaborated parameter, typed by [`type_of`].
///
/// It may hold a closed application unevaluated, as the arguments of a
/// function symbol do. `None` for one that still names a parameter.
pub fn elaborated_constant(ctx: &Context, value: PayloadValue) -> Option<ParamKey> {
    if is_symbolic(ctx, &value, true) {
        return None;
    }
    let ty = type_of(ctx, &value).ok()?;
    Some(constant(ctx, ty, value))
}

/// The attribute an instance binds a parameter to when its argument is `key`.
///
/// An expression is itself, and so is a constant whose declared type is closed,
/// as upstream binds a parameter to the typed attribute itself (`Writable :
/// type_of(AnyType)`). Any other constant is typed by its value alone.
/// `None` for a constant that still names a parameter.
pub fn elaborated_argument(ctx: &Context, key: ParamKey) -> Option<ParamKey> {
    let payload = key.get(ctx);
    let Some(value) = payload.node.as_constant() else {
        return Some(key);
    };
    if matches!(value, PayloadValue::Type(_)) || types_parametric(ctx, payload.ty) {
        return elaborated_constant(ctx, value.clone());
    }
    (!is_symbolic(ctx, value, true)).then_some(key)
}

/// The constant `value`, typed by [`type_of`]. One that names a parameter
/// is refused, since a constant has none anywhere below it.
pub fn constant_of(
    ctx: &Context,
    value: PayloadValue,
) -> std::result::Result<ParamKey, ParamError> {
    if is_symbolic(ctx, &value, false) {
        return Err(ParamError::NotConstant(spelled_value(ctx, &value)));
    }
    let ty = type_of(ctx, &value).map_err(|error| ParamError::Unsupported(error.to_string()))?;
    Ok(constant(ctx, ty, value))
}

/// Whether `value` names a parameter, as
/// [`ct_value_is_symbolic`] asks it; of an elaborated value when `keyed`
/// ([`is_elaborated_parametric`](crate::kgen::utils::is_elaborated_parametric)).
pub fn is_symbolic(ctx: &Context, value: &PayloadValue, keyed: bool) -> bool {
    let any = |values: &[PayloadValue]| values.iter().any(|value| is_symbolic(ctx, value, keyed));
    match value {
        PayloadValue::Pointer { memory, .. } => match memory {
            PayloadMemory::Dangling => false,
            PayloadMemory::Slots(cells) => cells.iter().any(|cell| match cell {
                PayloadCell::Written(value) => is_symbolic(ctx, value, keyed),
                PayloadCell::Empty => false,
            }),
        },
        PayloadValue::StoreToMem(values)
        | PayloadValue::Tuple(values)
        | PayloadValue::List(values)
        | PayloadValue::Set {
            elements: values, ..
        } => any(values),
        PayloadValue::Dict { entries, .. } => entries.iter().any(|entry| {
            is_symbolic(ctx, &entry.key, keyed) || is_symbolic(ctx, &entry.value, keyed)
        }),
        PayloadValue::Struct { fields, .. } => fields
            .iter()
            .any(|field| is_symbolic(ctx, &field.value, keyed)),
        PayloadValue::Type(ty) => parametric_in(ctx, *ty, keyed),
        PayloadValue::PopArray { element, elements } => {
            parametric_in(ctx, *element, keyed) || any(elements)
        }
        PayloadValue::Variant {
            alternatives,
            payload,
            ..
        } => alternatives.iter().any(|ty| parametric_in(ctx, *ty, keyed)) || any(payload),
        PayloadValue::FuncSymbol { arguments, .. } => arguments
            .iter()
            .any(|argument| is_parametric_argument(ctx, argument, keyed)),
        _ => false,
    }
}

/// `value` as a diagnostic spells it.
pub fn spelled_value(ctx: &Context, value: &PayloadValue) -> String {
    source(ctx, value).to_string()
}

/// The constant `value` of the type `ty`.
pub(crate) fn constant(ctx: &Context, ty: TypeHandle, value: PayloadValue) -> ParamKey {
    let node = PayloadNode::Constant(value);
    Uniqued::new(ctx, ParamPayload { ty, node })
}

/// The constant `value` at the type `ty`. A `!kgen.simd` storage holds its
/// vector's constants, a `!kgen.dtype` a dtype, and a builtin `ui8` its
/// lane. Any other type leaves the value typed by itself.
pub(super) fn typed_constant(
    ctx: &Context,
    value: PayloadValue,
    ty: TypeHandle,
) -> std::result::Result<ParamKey, ParamError> {
    let byte = || dyn_cast::<IntegerType>(ctx, ty).is_some_and(|ty| ty.width() == 8);
    let holds = domain::storage(ctx, ty).is_some() || isa::<DTypeType>(ctx, ty) || byte();
    if holds && !is_symbolic(ctx, &value, false) {
        return Ok(constant(ctx, ty, value));
    }
    constant_of(ctx, value)
}

/// Whether the type `ty` of a parameter is parametric, a type a compile-time
/// aggregate's holds among them.
fn types_parametric(ctx: &Context, ty: TypeHandle) -> bool {
    let any = |held: &[TypeHandle]| held.iter().any(|ty| types_parametric(ctx, *ty));
    if let Some(held) = dyn_cast::<MetaTupleType>(ctx, ty) {
        any(&held.0)
    } else if let Some(held) = dyn_cast::<MetaListType>(ctx, ty) {
        any(&held.0)
    } else if let Some(held) = dyn_cast::<MetaSetType>(ctx, ty) {
        any(&held.0)
    } else if let Some(held) = dyn_cast::<MetaDictType>(ctx, ty) {
        held.0.iter().any(|entry| any(&[entry.key, entry.value]))
    } else {
        is_parametric(ctx, ty)
    }
}
