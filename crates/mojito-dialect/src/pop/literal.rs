//! The exact literals of `pop`: upstream's `#pop.int_literal` and
//! `#pop.float_literal` (`POPAttrs.td`), which a library literal's type holds.

use std::fmt;

use pliron::combine::Parser;
use pliron::combine::parser::char::{char, digit, string};
use pliron::combine::{attempt, choice, many1, optional};
use pliron::context::Context;
use pliron::derive::{CloneAttributeIntoContext, CloneIntoContext, StableHash, pliron_attr};
use pliron::input_err;
use pliron::parsable::{IntoParseResult, Parsable, ParseResult, StateStream, StreamLocation};
use pliron::printable::{self, Printable};
use pliron::r#type::TypeHandle;

use mojito_common::literal::{FloatLiteral, IntLiteral};

use super::types::{FloatLiteralType, IntLiteralType};
use crate::kgen::param::ParamKey;
use crate::kgen::param::leaf::{LeafConstant, leaf_constants};
use crate::kgen::param::order::{Term, form};

/// `pop.int_literal<3>`: an integer of any size, of type `!pop.int_literal`.
#[pliron_attr(name = "pop.int_literal", format = "`<` $value `>`", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct IntLiteralAttr {
    pub value: IPInt,
}

impl IntLiteralAttr {
    pub fn get(ctx: &Context, value: impl Into<IntLiteral>) -> ParamKey {
        let value = IPInt(value.into());
        ParamKey::new(ctx, Self { value })
    }
}

impl LeafConstant for IntLiteralAttr {
    fn constant_type(&self, ctx: &Context) -> TypeHandle {
        IntLiteralType::get(ctx).into()
    }

    fn term(&self, _: &Context) -> Term {
        form(19, [Term::Int(self.value.0.clone())])
    }

    fn spell(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.value.0)
    }
}

/// `pop.float_literal<5|2>`, or `<neg_zero>`: an exact rational, of type
/// `!pop.float_literal`.
///
/// Upstream's is an infinity or a NaN too, which a division by zero folds to.
/// None is a [`FloatLiteral`], and that division stays an operator here.
#[pliron_attr(
    name = "pop.float_literal",
    format = "`<` $value `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct FloatLiteralAttr {
    pub value: IPRational,
}

impl FloatLiteralAttr {
    pub fn get(ctx: &Context, value: FloatLiteral) -> ParamKey {
        let value = IPRational(value);
        ParamKey::new(ctx, Self { value })
    }
}

impl LeafConstant for FloatLiteralAttr {
    fn constant_type(&self, ctx: &Context) -> TypeHandle {
        FloatLiteralType::get(ctx).into()
    }

    fn term(&self, _: &Context) -> Term {
        form(20, [Term::Float(self.value.0.clone())])
    }

    fn spell(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.value.0)
    }
}

leaf_constants! {
    IntLiteralAttr,
    FloatLiteralAttr,
}

impl ParamKey {
    /// The number a `!pop.int_literal` constant is.
    pub fn as_pop_int(self, ctx: &Context) -> Option<&IntLiteral> {
        self.dyn_cast::<IntLiteralAttr>(ctx)
            .map(|held| &held.value.0)
    }

    /// The number a `!pop.float_literal` constant is.
    pub fn as_pop_float(self, ctx: &Context) -> Option<&FloatLiteral> {
        self.dyn_cast::<FloatLiteralAttr>(ctx)
            .map(|held| &held.value.0)
    }
}

/// An integer of any size, upstream's `IPInt`.
#[derive(Hash, PartialEq, Eq, Debug, Clone)]
pub struct IPInt(pub IntLiteral);

pliron::impl_stable_hash_for_hash!(IPInt);
pliron::impl_clone_into_context_for_clone!(IPInt);

impl Printable for IPInt {
    fn fmt(&self, _: &Context, _: &printable::State, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Parsable for IPInt {
    type Arg = ();
    type Parsed = Self;

    fn parse<'a>(state_stream: &mut StateStream<'a>, (): ()) -> ParseResult<'a, Self> {
        let (value, _) = integer().parse_stream(state_stream).into_result()?;
        Ok(Self(value)).into_parse_result()
    }
}

/// An exact rational, upstream's `IPRational`, or a negative zero.
#[derive(Hash, PartialEq, Eq, Debug, Clone)]
pub struct IPRational(pub FloatLiteral);

pliron::impl_stable_hash_for_hash!(IPRational);
pliron::impl_clone_into_context_for_clone!(IPRational);

/// The numerator and the denominator, `|` between them as upstream writes them.
impl Printable for IPRational {
    fn fmt(&self, _: &Context, _: &printable::State, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_negative_zero() {
            return f.write_str(NEGATIVE_ZERO);
        }
        let value = self.0.as_rational();
        write!(f, "{}|{}", value.numer(), value.denom())
    }
}

impl Parsable for IPRational {
    type Arg = ();
    type Parsed = Self;

    fn parse<'a>(state_stream: &mut StateStream<'a>, (): ()) -> ParseResult<'a, Self> {
        let loc = state_stream.loc();
        let rational = integer().skip(char('|')).and(integer());
        let (parts, _) = choice((
            attempt(string(NEGATIVE_ZERO)).map(|_| None),
            rational.map(Some),
        ))
        .parse_stream(state_stream)
        .into_result()?;
        let text = parts.map_or_else(
            || "-0.0".to_string(),
            |(numerator, denominator)| format!("{numerator}/{denominator}"),
        );
        match FloatLiteral::parse_exact(&text) {
            Some(value) => Ok(Self(value)).into_parse_result(),
            None => input_err!(loc, "expected rational number with non-zero denominator")
                .into_parse_result(),
        }
    }
}

/// The spelling of the negative zero, which no rational is.
const NEGATIVE_ZERO: &str = "neg_zero";

/// A decimal integer of any size.
fn integer<'a>() -> impl Parser<StateStream<'a>, Output = IntLiteral> {
    optional(char('-')).and(many1::<String, _, _>(digit())).map(
        |(sign, digits): (Option<char>, String)| {
            let value = IntLiteral::parse_radix(&digits, 10).unwrap_or_else(|| 0_i64.into());
            if sign.is_some() { value.neg() } else { value }
        },
    )
}

#[cfg(test)]
mod tests {
    use pliron::attribute::AttrObj;
    use pliron::parsable::{Parsable, parse_from_str};

    use super::*;
    use crate::registered_context;

    /// A rational is read in any terms and written in the lowest, and one with a
    /// zero denominator, or with none, is refused.
    #[test]
    fn a_rational_is_written_in_its_lowest_terms() {
        let ctx = &mut registered_context();
        for (text, written) in [
            ("<2|4>", Some("<1|2>")),
            ("<-6|3>", Some("<-2|1>")),
            ("<0|5>", Some("<0|1>")),
            ("<neg_zero>", Some("<neg_zero>")),
            ("<1|0>", None),
            ("<3>", None),
            ("<inf>", None),
        ] {
            let text = format!("pop.float_literal {text}");
            let parsed = parse_from_str(AttrObj::parser(()), ctx, &text).ok();
            let printed = parsed.map(|parsed| parsed.disp(ctx).to_string());
            let written = written.map(|written| format!("pop.float_literal {written}"));
            assert_eq!(printed, written, "{text}");
        }
    }
}
