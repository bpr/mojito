//! The constant payload: one [`PayloadValue`] form per [`CtValue`] form,
//! each documented with the upstream attribute it stands for.
//!
//! A value is held inline rather than uniqued: the constant node holding it
//! is itself uniqued, so equal constants already share one key. Recursion
//! goes through `Vec`, as Pliron prints no `Box`; a form Rust spells with a
//! `Box` or an `Option<Box>` checks its arity on export.

use core::fmt;

use pliron::context::Context;
use pliron::derive::{CloneIntoContext, StableHash, format};
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_common::literal::{FloatLiteral, IntLiteral};
use mojito_types::ct::{CtLane, CtValue, FuncSymbolRef, GeneratorValue, KgenTarget};
use mojito_types::origin::Origin;
use mojito_types::param_expr::ParamContext;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{GeneratorTy, OriginKind, TyArg, TyKind};

use super::{ParamKey, export_key, export_ty, import_key};
use crate::carrier::{Encoded, MirTyType};
use crate::spelled::spelled_leaf;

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
    /// `#lit.store_to_mem`: the referent, exactly one element.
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

/// A [`Dtype`], spelled by its `DType.<name>`.
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy)]
pub struct PayloadDtype(pub Dtype);

spelled_leaf!(PayloadDtype, Dtype, "dtype", Dtype::name, Dtype::from_name);

/// One SIMD lane ([`CtLane`]).
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadLane {
    Int(Wide),
    /// The bits of the lane's `Float64`.
    Float(u64),
    Bool(bool),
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

/// One argument of a function symbol ([`TyArg`]).
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadTyArg {
    Ty(TypeHandle),
    Val(ParamKey),
    /// An origin, an encoded leaf until the `lit` origin attributes land.
    #[format("`<` $origin `, ` $kind `>`")]
    Origin {
        origin: Encoded<Origin>,
        kind: PayloadOriginKind,
    },
}

/// An [`OriginKind`]: `!lit.origin` or `!lit.origin.set`.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadOriginKind {
    Origin,
    Set,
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
        ty.as_ref().map(|ty| MirTyType::handle(ctx, ty)).transpose()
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
            lanes: lanes
                .iter()
                .map(|lane| match lane {
                    CtLane::Int(value) => PayloadLane::Int(Wide(*value)),
                    CtLane::Float(bits) => PayloadLane::Float(*bits),
                    CtLane::Bool(value) => PayloadLane::Bool(*value),
                })
                .collect(),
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
                .map(|ty| MirTyType::handle(ctx, ty))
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
        CtValue::Type(ty) => PayloadValue::Type(MirTyType::handle(ctx, ty)?),
        CtValue::Trait(traits) => PayloadValue::Trait(traits.clone()),
        CtValue::KgenString(text) => PayloadValue::KgenString(text.clone()),
        CtValue::PopIntLiteral(literal) => PayloadValue::PopIntLiteral(literal.to_string()),
        CtValue::PopFloatLiteral(literal) => PayloadValue::PopFloatLiteral(literal.to_string()),
        CtValue::MlirAttr(text) => PayloadValue::MlirAttr(text.clone()),
        CtValue::KgenTarget(target) => PayloadValue::KgenTarget(PayloadTarget {
            triple: target.triple.clone(),
            stdlib_plugin: target.stdlib_plugin.clone(),
            arch: target.arch.clone(),
            features: target.features.clone(),
            data_layout: target.data_layout.clone(),
            index_bit_width: target.index_bit_width,
            simd_bit_width: target.simd_bit_width,
        }),
        CtValue::PopArray { element, elements } => PayloadValue::PopArray {
            element: MirTyType::handle(ctx, element)?,
            elements: list(elements)?,
        },
        CtValue::Generator(generator) => {
            let ty = TyKind::Generator(Box::new(GeneratorTy {
                params: generator.params.clone(),
                result: generator.result(),
            }));
            PayloadValue::Generator {
                ty: MirTyType::handle(ctx, &ty.into())?,
                body: import_key(ctx, &generator.body)?,
            }
        }
        CtValue::FuncSymbol(reference) => PayloadValue::FuncSymbol {
            symbol: reference.symbol.as_str().to_string(),
            arguments: reference
                .arguments
                .iter()
                .map(|argument| {
                    Ok(match argument {
                        TyArg::Ty(ty) => PayloadTyArg::Ty(MirTyType::handle(ctx, ty)?),
                        TyArg::Val(expr) => PayloadTyArg::Val(import_key(ctx, expr)?),
                        TyArg::Origin(origin, kind) => PayloadTyArg::Origin {
                            origin: Encoded::new(origin)?,
                            kind: match kind {
                                OriginKind::Origin => PayloadOriginKind::Origin,
                                OriginKind::Set => PayloadOriginKind::Set,
                            },
                        },
                    })
                })
                .collect::<Result<_>>()?,
        },
        CtValue::RemovedArg => PayloadValue::RemovedArg,
    })
}

/// The value `value` holds, its expressions rebuilt into `params`.
pub fn export_value(ctx: &Context, params: &ParamContext, value: &PayloadValue) -> Result<CtValue> {
    let list = |values: &[PayloadValue]| {
        values
            .iter()
            .map(|value| export_value(ctx, params, value))
            .collect::<Result<Vec<_>>>()
    };
    let ty = |handle: TypeHandle| export_ty(ctx, params, handle);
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
            lanes: lanes
                .iter()
                .map(|lane| match lane {
                    PayloadLane::Int(value) => CtLane::Int(value.0),
                    PayloadLane::Float(bits) => CtLane::Float(*bits),
                    PayloadLane::Bool(value) => CtLane::Bool(*value),
                })
                .collect(),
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
        PayloadValue::KgenTarget(target) => CtValue::KgenTarget(Box::new(KgenTarget {
            triple: target.triple.clone(),
            stdlib_plugin: target.stdlib_plugin.clone(),
            arch: target.arch.clone(),
            features: target.features.clone(),
            data_layout: target.data_layout.clone(),
            index_bit_width: target.index_bit_width,
            simd_bit_width: target.simd_bit_width,
        })),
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
            arguments: arguments
                .iter()
                .map(|argument| {
                    Ok(match argument {
                        PayloadTyArg::Ty(handle) => TyArg::Ty(ty(*handle)?),
                        PayloadTyArg::Val(key) => TyArg::Val(export_key(ctx, params, *key)?),
                        PayloadTyArg::Origin { origin, kind } => TyArg::Origin(
                            origin.decode()?,
                            match kind {
                                PayloadOriginKind::Origin => OriginKind::Origin,
                                PayloadOriginKind::Set => OriginKind::Set,
                            },
                        ),
                    })
                })
                .collect::<Result<_>>()?,
        }),
        PayloadValue::RemovedArg => CtValue::RemovedArg,
    })
}

fn int_literal(digits: &str) -> Result<IntLiteral> {
    IntLiteral::parse_radix(digits, 10).map_or_else(
        || input_err_noloc!("`{digits}` is no decimal integer literal"),
        Ok,
    )
}

fn float_literal(text: &str) -> Result<FloatLiteral> {
    FloatLiteral::parse_exact(text).map_or_else(
        || input_err_noloc!("`{text}` is no exact float literal"),
        Ok,
    )
}
