//! Pliron's own integer attribute as a parameter expression, upstream's
//! `IntegerParameterAttr` (`KGENAttrInterfaces.cpp`): a builtin `i1` or `ui8`.

use std::fmt;

use pliron::builtin::attributes::IntegerAttr;
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::Context;
use pliron::r#type::{TypeHandle, TypedHandle};
use pliron::utils::apint::{APInt, bw};

use mojito_ast::ast::Dtype;

use super::ParamKey;
use super::error::ParamError;
use super::lane::CtLane;
use super::order::{Term, digits_term};
use super::simd::{SIMDAttr, lanes_term};
use crate::display::{Held, PrinterContext, truth_spelling};
use crate::kgen::attr_interfaces::{ParameterAttr, SubElementReplacer};
use crate::mojito;
use crate::mojito::IndexType;
use crate::registration::register_attr_interfaces;
use crate::types::{dyn_cast, isa};

/// The integer attribute the constant `value` is at the type `ty`: an `index`,
/// an `i1`, or a `ui8`. `None` for any other type, and for a value it holds
/// none of.
pub(super) fn builtin(ctx: &Context, ty: TypeHandle, lane: &CtLane) -> Option<ParamKey> {
    if isa::<IndexType>(ctx, ty) {
        let CtLane::Int(value) = lane else {
            return None;
        };
        return i64::try_from(*value)
            .ok()
            .map(|value| mojito::integer::IntegerAttr::get(ctx, value));
    }
    let shape = dyn_cast::<IntegerType>(ctx, ty).map(|ty| (ty.width(), ty.signedness()))?;
    let bits = match (shape, lane) {
        ((1, Signedness::Signless), CtLane::Bool(value)) => u64::from(*value),
        ((8, Signedness::Unsigned), CtLane::Int(value)) => u64::from(u8::try_from(*value).ok()?),
        _ => return None,
    };
    let ty = TypedHandle::<IntegerType>::from_handle(ty, ctx).ok()?;
    let value = APInt::from_u64(bits, bw(shape.0 as usize));
    Some(ParamKey::new(ctx, IntegerAttr::new(ty, value)))
}

/// The lane the integer attribute `held` is in the storage of its type.
/// `None` at a type no constant is made at.
fn stored(ctx: &Context, held: &IntegerAttr) -> Option<(Dtype, CtLane)> {
    let ty = held.get_type();
    let bits = held.value().to_u64();
    let ty = ty.deref(ctx);
    match (ty.width(), ty.signedness()) {
        (1, Signedness::Signless) => Some((Dtype::Bool, CtLane::Bool(bits != 0))),
        (8, Signedness::Unsigned) => Some((Dtype::UInt8, CtLane::Int(bits.into()))),
        _ => None,
    }
}

/// The decimal `held` prints as, negative where a type that is not unsigned
/// reads its sign bit.
fn decimal(ctx: &Context, held: &IntegerAttr) -> String {
    let signedness = held.get_type().deref(ctx).signedness();
    (held.value()).to_string_decimal(signedness != Signedness::Unsigned)
}

impl ParamKey {
    /// The value of a builtin `i1` or `ui8` constant, as its storage holds it.
    pub(super) fn builtin_lane(self, ctx: &Context) -> Option<(Dtype, CtLane)> {
        stored(ctx, self.dyn_cast::<IntegerAttr>(ctx)?)
    }
}

impl ParameterAttr for IntegerAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        match stored(ctx, self) {
            Some((dtype, lane)) => SIMDAttr::get(ctx, ty, dtype, &[lane]),
            None => self.key(ctx),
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
        _: &Context,
        key: ParamKey,
        _: &mut dyn SubElementReplacer,
    ) -> Result<ParamKey, ParamError> {
        Ok(key)
    }

    fn rank(&self, _: &Context) -> u8 {
        0
    }

    fn terms(&self, ctx: &Context) -> Vec<Term> {
        vec![stored(ctx, self).map_or_else(
            || digits_term(&decimal(ctx, self)),
            |(dtype, lane)| lanes_term(Some(dtype), &[lane]),
        )]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        key: ParamKey,
        _: u8,
    ) -> fmt::Result {
        match stored(printer.ctx, self) {
            Some((_, CtLane::Bool(value))) => f.write_str(truth_spelling(value)),
            Some(_) => write!(f, "{}", printer.source(Held(key))),
            None => f.write_str(&decimal(printer.ctx, self)),
        }
    }
}

register_attr_interfaces! {
    ParameterAttr => [IntegerAttr],
}
