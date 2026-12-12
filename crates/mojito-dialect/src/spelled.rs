//! Leaves spelled by a stable name: a newtype over a Mojito enum that has a
//! name and its inverse, printed as that name (an identifier) and parsed
//! back through the inverse. Stable hashing is over the name, so it holds
//! across builds that reorder the enum.

/// Implement `Printable`, `Parsable`, `StableHash`, and `CloneIntoContext`
/// for `$leaf($inner)`, spelled by `$name` and read back by `$from_name`.
macro_rules! spelled_leaf {
    ($leaf:ident, $inner:ty, $what:literal, $name:path, $from_name:path) => {
        impl ::pliron::printable::Printable for $leaf {
            fn fmt(
                &self,
                _: &::pliron::context::Context,
                _: &::pliron::printable::State,
                f: &mut ::core::fmt::Formatter<'_>,
            ) -> ::core::fmt::Result {
                f.write_str($name(self.0))
            }
        }

        impl ::pliron::parsable::Parsable for $leaf {
            type Arg = ();
            type Parsed = Self;

            fn parse<'a>(
                state_stream: &mut ::pliron::parsable::StateStream<'a>,
                (): Self::Arg,
            ) -> ::pliron::parsable::ParseResult<'a, Self> {
                use ::pliron::parsable::{IntoParseResult, StreamLocation};
                let loc = state_stream.loc();
                let (name, _) =
                    <::pliron::identifier::Identifier as ::pliron::parsable::Parsable>::parse(
                        state_stream,
                        (),
                    )?;
                match $from_name(::core::convert::AsRef::<str>::as_ref(&name)) {
                    Some(inner) => Ok(Self(inner)).into_parse_result(),
                    None => {
                        ::pliron::input_err!(loc, "`{}` is no {}", name, $what).into_parse_result()
                    }
                }
            }
        }

        impl ::pliron::irbuild::decontext::StableHash for $leaf {
            fn stable_hash(
                &self,
                _: &::pliron::context::Context,
                mut state: &mut dyn ::core::hash::Hasher,
            ) {
                ::core::hash::Hash::hash(::core::stringify!($leaf), &mut state);
                ::core::hash::Hash::hash($name(self.0), &mut state);
            }
        }

        ::pliron::impl_clone_into_context_for_clone!($leaf);
    };
}

pub(crate) use spelled_leaf;
