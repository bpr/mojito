//! The constant lanes of a `SIMD`, a `Bool`, or their storage: upstream's
//! `SIMDAttr` (`KGENAttrs.td`).

use std::fmt;

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::combine::parser::char::{char, spaces, string};
use pliron::combine::{Parser, attempt, between, choice, sep_by};
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{CloneAttributeIntoContext, CloneIntoContext, StableHash, pliron_attr};
use pliron::irfmt::parsers::{int_parser, quoted_string_parser};
use pliron::parsable::{IntoParseResult, Parsable, ParseResult, StateStream, StreamLocation};
use pliron::printable::{self, Printable};
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::{input_err, input_err_noloc};

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;

use super::domain::{held_vector, is_struct, known, vector};
use super::error::ParamError;
use super::lane::CtLane;
use super::order::{Term, form, integer as integer_term, list, number};
use super::{ParamKey, integer};
use crate::display::{Held, PrinterContext, truth_spelling};
use crate::kgen::attr_interfaces::{ParameterAttr, SubElementReplacer, replace_type};
use crate::lit::application::simd;
use crate::named_types;
use crate::registration::register_attr_interfaces;
use crate::types::PayloadDtype;

/// One lane and its dtype, upstream's `DTypeValue`.
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct DTypeValue {
    pub dtype: PayloadDtype,
    pub lane: PayloadLane,
}

/// `kgen.simd<1, 2 : type>`: the lanes of a constant of the type.
///
/// Upstream's is typed by `!kgen.simd` alone and stands in the
/// `#lit.struct` an `Int` is. A constant struct here is typed by its name, so
/// the lanes are typed as the library's `SIMD` or `Bool` themselves.
///
/// The text writes every lane, where upstream's writes equal ones once, so a
/// wrong count shows. A lane takes its dtype from the type.
#[pliron_attr(name = "kgen.simd")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct SIMDAttr {
    pub values: Vec<DTypeValue>,
    pub ty: TypeHandle,
}

impl SIMDAttr {
    /// The constant `lanes`, each of `dtype`, at the type `ty`: an integer
    /// attribute at an `index`, an `i1`, or a `ui8`, and this class at any other.
    pub fn get(ctx: &Context, ty: TypeHandle, dtype: Dtype, lanes: &[CtLane]) -> ParamKey {
        if let [lane] = lanes
            && let Some(builtin) = integer::builtin(ctx, ty, lane)
        {
            return builtin;
        }
        let values = lanes
            .iter()
            .map(|lane| DTypeValue {
                dtype: PayloadDtype(dtype),
                lane: PayloadLane::import(lane),
            })
            .collect();
        ParamKey::new(ctx, Self { values, ty })
    }

    /// The dtype of the lanes; `None` of no lane.
    pub fn dtype(&self) -> Option<Dtype> {
        self.values.first().map(|value| value.dtype.0)
    }

    pub fn lanes(&self) -> Vec<CtLane> {
        self.values.iter().map(|value| value.lane.lane()).collect()
    }
}

/// Upstream's `SIMDAttr::verify`.
impl Verify for SIMDAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some((dtype, width)) = lanes_of(ctx, self.ty) else {
            return input_err_noloc!("SIMD attribute requires fully-resolved SIMD type");
        };
        if i64::try_from(self.values.len()) != Ok(width) {
            return input_err_noloc!(
                "wrong number of elements, got {} but expected {width}",
                self.values.len()
            );
        }
        if self.values.iter().any(|value| value.dtype.0 != dtype) {
            return input_err_noloc!(
                "all elements must have dtype {} but the first element is {}",
                dtype.name(),
                self.dtype().map_or("absent", Dtype::name)
            );
        }
        Ok(())
    }
}

impl Printable for SIMDAttr {
    fn fmt(
        &self,
        ctx: &Context,
        state: &printable::State,
        f: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        f.write_str("<")?;
        for (at, value) in self.values.iter().enumerate() {
            if at > 0 {
                f.write_str(", ")?;
            }
            match &value.lane {
                PayloadLane::Int(value) => write!(f, "{}", value.0)?,
                PayloadLane::Bool(value) => write!(f, "{value}")?,
                PayloadLane::Float(bits) => write!(f, "\"{}\"", float_text(*bits))?,
            }
        }
        f.write_str(" : ")?;
        Printable::fmt(&self.ty, ctx, state, f)?;
        f.write_str(">")
    }
}

impl Parsable for SIMDAttr {
    type Arg = ();
    type Parsed = Self;

    fn parse<'a>(state_stream: &mut StateStream<'a>, (): ()) -> ParseResult<'a, Self> {
        let loc = state_stream.loc();
        let lane = choice((
            attempt(string("true")).map(|_| Some(CtLane::Bool(true))),
            attempt(string("false")).map(|_| Some(CtLane::Bool(false))),
            quoted_string_parser().map(|text: String| float_bits(&text).map(CtLane::Float)),
            int_parser::<i128>().map(|value| Some(CtLane::Int(value))),
        ));
        let ((lanes, ty), _) = between(
            char('<').skip(spaces()),
            char('>'),
            sep_by::<Vec<Option<CtLane>>, _, _, _>(lane.skip(spaces()), char(',').skip(spaces()))
                .skip(char(':').skip(spaces()))
                .and(TypeHandle::parser(())),
        )
        .parse_stream(state_stream)
        .into_result()?;
        let ctx = &*state_stream.state.ctx;
        let Some(lanes) = lanes.into_iter().collect::<Option<Vec<_>>>() else {
            return input_err!(loc, "failed to parse floating point value").into_parse_result();
        };
        // An unresolved type is the verifier's to refuse.
        let dtype = lanes_of(ctx, ty).map(|(dtype, _)| dtype);
        let fits = |lane: &CtLane| match (dtype, lane) {
            (None, _) => true,
            (Some(dtype), CtLane::Bool(_)) => dtype == Dtype::Bool,
            (Some(dtype), CtLane::Float(_)) => dtype.is_float(),
            (Some(dtype), CtLane::Int(_)) => dtype != Dtype::Bool && !dtype.is_float(),
        };
        if !lanes.iter().all(fits) {
            return input_err!(loc, "a value is no `{}`", dtype.map_or("lane", Dtype::name))
                .into_parse_result();
        }
        let values = lanes
            .iter()
            .map(|lane| DTypeValue {
                dtype: PayloadDtype(dtype.unwrap_or(match lane {
                    CtLane::Int(_) => Dtype::Int,
                    CtLane::Float(_) => Dtype::Float64,
                    CtLane::Bool(_) => Dtype::Bool,
                })),
                lane: PayloadLane::import(lane),
            })
            .collect();
        Ok(Self { values, ty }).into_parse_result()
    }
}

impl TypedAttrInterface for SIMDAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

impl ParameterAttr for SIMDAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        match self.dtype() {
            Some(dtype) => Self::get(ctx, ty, dtype, &self.lanes()),
            None => ParamKey::new(ctx, Self { ty, ..self.clone() }),
        }
    }

    fn is_constant(&self, _: &Context) -> bool {
        true
    }

    fn is_closed(&self, _: &Context) -> bool {
        true
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        replace_type(ctx, key, walk)
    }

    fn rank(&self, _: &Context) -> u8 {
        0
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![lanes_term(self.dtype(), &self.lanes())]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        key: ParamKey,
        _: u8,
    ) -> fmt::Result {
        match self.lanes().as_slice() {
            [CtLane::Bool(value)] if held_vector(printer.ctx, self.ty).is_none() => {
                f.write_str(truth_spelling(*value))
            }
            _ => write!(f, "{}", printer.source(Held(key))),
        }
    }
}

impl ParamKey {
    /// The constant typed by its lanes alone: itself where a `SIMD` or a `Bool`
    /// types it, and otherwise the library's type of its storage. `None` for a
    /// constant of another class.
    pub(super) fn owned_lanes(self, ctx: &Context) -> Option<Self> {
        let held = self.dyn_cast::<SIMDAttr>(ctx)?;
        if vector(ctx, held.ty).is_some() || is_struct(ctx, held.ty, LangItem::Bool) {
            return Some(self);
        }
        let ty = match (held.dtype()?, held.values.len()) {
            (Dtype::Bool, 1) => named_types::bool(ctx),
            (dtype, width) => simd(ctx, dtype, width as i64),
        };
        Some(self.retyped(ctx, ty))
    }
}

/// One SIMD lane ([`CtLane`]).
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

/// An `i128` lane, which Pliron clones into no other context itself.
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy)]
pub struct Wide(pub i128);

pliron::impl_stable_hash_for_hash!(Wide);
pliron::impl_clone_into_context_for_clone!(Wide);

/// The dtype and the lane count a constant of the type `ty` has.
fn lanes_of(ctx: &Context, ty: TypeHandle) -> Option<(Dtype, i64)> {
    if is_struct(ctx, ty, LangItem::Bool) {
        return Some((Dtype::Bool, 1));
    }
    known(ctx, &held_vector(ctx, ty)?)
}

/// The term of lanes in the canonical order: an `Int`'s, a `UInt`'s, a
/// `Float64`'s, and a `Bool`'s is its value's, and a vector's its lanes'.
pub(super) fn lanes_term(dtype: Option<Dtype>, lanes: &[CtLane]) -> Term {
    match (dtype, lanes) {
        (Some(Dtype::Int), [CtLane::Int(value)]) => integer_term((*value as i64).into(), 0),
        (Some(Dtype::UInt), [CtLane::Int(value)]) => integer_term((*value as u64).into(), 1),
        (Some(Dtype::Float64), [CtLane::Float(bits)]) => form(1, [number(*bits)]),
        (_, [CtLane::Bool(value)]) => form(3, [number(*value)]),
        _ => form(
            11,
            [
                number(dtype.map_or(0, Dtype::code)),
                list(lanes, |lane| match lane {
                    CtLane::Int(value) => form(0, [number(*value)]),
                    CtLane::Float(bits) => form(1, [number(*bits)]),
                    CtLane::Bool(value) => form(2, [number(*value)]),
                }),
            ],
        ),
    }
}

/// The `Float64` of `bits` as text [`float_bits`] reads back: its shortest
/// decimal, and a NaN with its payload unless it is the canonical one.
fn float_text(bits: u64) -> String {
    let value = f64::from_bits(bits);
    if !value.is_nan() {
        format!("{value:?}")
    } else if bits == f64::NAN.to_bits() {
        "nan".to_string()
    } else {
        format!("nan({bits:#x})")
    }
}

fn float_bits(text: &str) -> Option<u64> {
    let payload = text
        .strip_prefix("nan(0x")
        .and_then(|text| text.strip_suffix(')'));
    match payload {
        Some(payload) => u64::from_str_radix(payload, 16).ok(),
        None => text.parse::<f64>().ok().map(f64::to_bits),
    }
}

register_attr_interfaces! {
    TypedAttrInterface => [SIMDAttr],
    ParameterAttr => [SIMDAttr],
}
