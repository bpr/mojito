//! How a checked node encodes: as an MLIR bytecode op does
//! (`BytecodeWriter::writeOp`), an encoding mask naming the attributes the
//! node holds, then its always-present parts, then those attributes alone,
//! in the mask's bit order. An absent attribute writes nothing.

use super::{CheckedExpr, CheckedStmt, EffectFacts, ValueCategory};

masked_node! {
    CheckedExpr {
        parts {
            op,
            span,
            source: Option<String> => mojito_ast::ast::statement_module,
            syntax_id: mojito_common::token::SyntaxId => mojito_common::token::node_syntax,
        }
        packed category: ValueCategory;
        // By measured frequency in the std package, so the common seven
        // bits share the mask's first varint byte.
        attributes {
            ty,
            place_ty,
            binding,
            binding_ty,
            effects,
            comprehension_bindings,
            call_transfers,
        }
    }
}

masked_node! {
    CheckedStmt {
        parts {
            op,
            span,
            module: Option<String> => mojito_ast::ast::statement_module,
            syntax_id: mojito_common::token::SyntaxId => mojito_common::token::node_syntax,
        }
        attributes {
            binding,
            binding_ty,
        }
    }
}

/// A node attribute the encoding mask can name absent.
trait Attribute: Default {
    type Value: serde::Serialize + serde::de::DeserializeOwned;

    /// What the attribute writes, when it is present.
    fn value(&self) -> Option<&Self::Value>;

    fn from_value(value: Self::Value) -> Self;
}

impl<T: serde::Serialize + serde::de::DeserializeOwned> Attribute for Option<T> {
    type Value = T;

    fn value(&self) -> Option<&T> {
        self.as_ref()
    }

    fn from_value(value: T) -> Self {
        Some(value)
    }
}

impl<T: serde::Serialize + serde::de::DeserializeOwned> Attribute for Vec<T> {
    type Value = Self;

    fn value(&self) -> Option<&Self> {
        (!self.is_empty()).then_some(self)
    }

    fn from_value(value: Self) -> Self {
        value
    }
}

impl Attribute for EffectFacts {
    type Value = Self;

    fn value(&self) -> Option<&Self> {
        let Self {
            raises,
            may_suspend,
            diverges,
            invalidations,
        } = self;
        (raises.is_some() || *may_suspend || *diverges || !invalidations.is_empty()).then_some(self)
    }

    fn from_value(value: Self) -> Self {
        value
    }
}

/// A node part the encoding mask carries in its low bits.
trait Packed: Sized {
    const BITS: u32;

    fn code(self) -> u16;

    fn from_code(code: u16) -> Option<Self>;
}

impl Packed for ValueCategory {
    const BITS: u32 = 2;

    fn code(self) -> u16 {
        match self {
            Self::Value => 0,
            Self::Place => 1,
            Self::Type => 2,
            Self::CompileTime => 3,
        }
    }

    fn from_code(code: u16) -> Option<Self> {
        match code {
            0 => Some(Self::Value),
            1 => Some(Self::Place),
            2 => Some(Self::Type),
            3 => Some(Self::CompileTime),
            _ => None,
        }
    }
}

/// The `Serialize` and `Deserialize` of a node that encodes as an encoding
/// mask, its parts, and the attributes the mask names.
macro_rules! masked_node {
    (
        $node:ident {
            parts { $($part:ident $(: $part_ty:ty => $codec:path)?,)* }
            $(packed $packed:ident: $packed_ty:ty;)?
            attributes { $($attribute:ident,)* }
        }
    ) => {
        const _: () = assert!(
            masked_node!(@bits $($packed_ty)?) + [$(stringify!($attribute)),*].len() as u32
                <= u16::BITS,
            "the encoding mask is a u16",
        );

        impl serde::Serialize for $node {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                use serde::ser::SerializeTuple;
                let present = [$(Attribute::value(&self.$attribute).is_some()),*];
                let mask = present.iter().enumerate().fold(
                    masked_node!(@code self $($packed)?),
                    |mask, (index, &present)| {
                        mask | u16::from(present) << (masked_node!(@bits $($packed_ty)?) as usize + index)
                    },
                );
                let parts = [$(stringify!($part)),*].len();
                let present = present.iter().filter(|&&present| present).count();
                let mut tuple = serializer.serialize_tuple(1 + parts + present)?;
                tuple.serialize_element(&mask)?;
                $(masked_node!(@encode tuple, self.$part $(, $part_ty, $codec)?);)*
                $(
                    if let Some(value) = Attribute::value(&self.$attribute) {
                        tuple.serialize_element(value)?;
                    }
                )*
                tuple.end()
            }
        }

        impl<'de> serde::Deserialize<'de> for $node {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = $node;

                    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                        formatter.write_str(concat!("a masked ", stringify!($node)))
                    }

                    fn visit_seq<A: serde::de::SeqAccess<'de>>(
                        self,
                        mut seq: A,
                    ) -> Result<$node, A::Error> {
                        let mut read = 0;
                        let mut next = || {
                            read += 1;
                            read
                        };
                        let mask: u16 = seq
                            .next_element()?
                            .ok_or_else(|| serde::de::Error::invalid_length(next(), &self))?;
                        let bits = masked_node!(@bits $($packed_ty)?);
                        let attributes = [$(stringify!($attribute)),*].len() as u32;
                        if u32::from(mask).checked_shr(bits + attributes).unwrap_or(0) != 0 {
                            return Err(serde::de::Error::custom(format!(
                                concat!("a ", stringify!($node), " mask names unknown attributes: {:#x}"),
                                mask
                            )));
                        }
                        $(
                            let $part = masked_node!(@decode seq $(, $part_ty, $codec)?)
                                .ok_or_else(|| serde::de::Error::invalid_length(next(), &self))?;
                        )*
                        $(
                            let $packed = <$packed_ty as Packed>::from_code(
                                mask & ((1 << <$packed_ty as Packed>::BITS) - 1),
                            )
                            .ok_or_else(|| serde::de::Error::custom("an unknown packed code"))?;
                        )?
                        let mut named = (bits..).map(|bit| mask & (1 << bit) != 0);
                        $(
                            let $attribute = if named.next() == Some(true) {
                                Attribute::from_value(
                                    seq.next_element()?.ok_or_else(|| {
                                        serde::de::Error::invalid_length(next(), &self)
                                    })?,
                                )
                            } else {
                                Default::default()
                            };
                        )*
                        Ok($node {
                            id: Default::default(),
                            $($part,)*
                            $($packed,)?
                            $($attribute,)*
                        })
                    }
                }

                let parts = [$(stringify!($part)),*].len();
                let attributes = [$(stringify!($attribute)),*].len();
                deserializer.deserialize_tuple(1 + parts + attributes, Visitor)
            }
        }
    };
    (@bits) => { 0 };
    (@bits $packed_ty:ty) => { <$packed_ty as Packed>::BITS };
    (@code $node:ident) => { 0 };
    (@code $node:ident $packed:ident) => { Packed::code($node.$packed) };
    (@encode $tuple:ident, $value:expr) => {
        $tuple.serialize_element(&$value)?
    };
    (@encode $tuple:ident, $value:expr, $part_ty:ty, $codec:path) => {{
        struct Part<'a>(&'a $part_ty);

        impl serde::Serialize for Part<'_> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                use $codec as codec;
                codec::serialize(self.0, serializer)
            }
        }

        $tuple.serialize_element(&Part(&$value))?
    }};
    (@decode $seq:ident) => {
        $seq.next_element()?
    };
    (@decode $seq:ident, $part_ty:ty, $codec:path) => {{
        struct Part($part_ty);

        impl<'de> serde::Deserialize<'de> for Part {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                use $codec as codec;
                codec::deserialize(deserializer).map(Self)
            }
        }

        $seq.next_element::<Part>()?.map(|part| part.0)
    }};
}

use masked_node;

#[cfg(test)]
mod tests {
    use super::super::{CheckedCallTransfer, CheckedOp, CheckedTransferDest};
    use super::*;
    use crate::ast_type::AstType;
    use mojito_common::owner::OwnerId;
    use mojito_dialect::bytecode::{Section, SectionWriter, decoding, encoding};
    use mojito_dialect::kgen::param::value::{PayloadValue, constant};
    use pliron::context::Context;
    use std::sync::Arc;

    fn node(ctx: &Context) -> CheckedExpr {
        CheckedExpr {
            id: super::super::CheckedNodeId::default(),
            op: CheckedOp::Bool(true),
            span: (3, 7),
            source: None,
            syntax_id: mojito_common::token::SyntaxId(0),
            ty: Some(AstType::int(ctx)),
            place_ty: None,
            binding_ty: None,
            category: ValueCategory::Place,
            binding: None,
            effects: EffectFacts::default(),
            comprehension_bindings: Vec::new(),
            call_transfers: Vec::new(),
        }
    }

    /// `node`'s record and the section its types are entries of.
    fn encode(ctx: &Context, node: &CheckedExpr) -> (Vec<u8>, Arc<Section>) {
        let mut section = SectionWriter::new(None);
        let bytes = encoding(ctx, &mut section, || {
            mojito_common::owner::encoding_packaged_owners(|| postcard::to_stdvec(node))
        })
        .expect("encodes");
        let entries = section.finish();
        let range = 0..entries.len();
        let section = Section::new(Arc::new(entries), range, None).expect("opens");
        (bytes, Arc::new(section))
    }

    fn decode(
        ctx: &mut Context,
        bytes: &[u8],
        section: &Arc<Section>,
    ) -> Result<CheckedExpr, postcard::Error> {
        section.attach(ctx);
        decoding(ctx, section, || {
            mojito_common::owner::encoding_packaged_owners(|| postcard::from_bytes(bytes))
        })
    }

    fn assert_round_trips(ctx: &mut Context, node: &CheckedExpr) -> Vec<u8> {
        let (bytes, section) = encode(ctx, node);
        // Outside an occurrence encoding a node draws a fresh syntax id.
        let decoded = CheckedExpr {
            syntax_id: node.syntax_id,
            ..decode(ctx, &bytes, &section).expect("decodes")
        };
        assert_eq!(format!("{decoded:?}"), format!("{node:?}"));
        bytes
    }

    #[test]
    fn a_node_writes_only_the_attributes_it_has() {
        let ctx = &mut Context::new();
        let node_with_type = node(ctx);
        let bytes = assert_round_trips(ctx, &node_with_type);
        // Category `Place` (1) in bits 0-1, `ty` in bit 2.
        assert_eq!(bytes[0], 0b101, "a one-byte mask");
        let mut bare = node(ctx);
        bare.ty = None;
        // The first entry of the section is its only type.
        assert_eq!(encode(ctx, &bare).0.len() + 1, bytes.len());
    }

    #[test]
    fn a_node_with_every_attribute_round_trips() {
        let ctx = &mut Context::new();
        let node = CheckedExpr {
            place_ty: Some(AstType::bool(ctx)),
            binding_ty: Some(AstType::int(ctx)),
            category: ValueCategory::CompileTime,
            binding: Some(OwnerId(4)),
            effects: EffectFacts {
                raises: None,
                may_suspend: true,
                diverges: false,
                invalidations: Vec::new(),
            },
            call_transfers: vec![CheckedCallTransfer {
                dest: CheckedTransferDest::Receiver,
                dest_path: Vec::new(),
                sources: Vec::new(),
                mutable: true,
            }],
            ..node(ctx)
        };
        let bytes = assert_round_trips(ctx, &node);
        assert!(bytes[0] & 0x80 != 0, "a two-byte mask");
    }

    #[test]
    fn a_parameter_constant_round_trips() {
        let ctx = &mut Context::new();
        let node = CheckedExpr {
            op: CheckedOp::ParamConstant {
                value: constant(ctx, AstType::bool(ctx).0, PayloadValue::Bool(true)).into(),
                literal_target: Some(AstType::int(ctx)),
                applications: vec![super::super::CheckedNodeId(2)],
                lifted: Some(super::super::CheckedNodeId(3)),
            },
            category: ValueCategory::Value,
            ..node(ctx)
        };
        assert_round_trips(ctx, &node);
    }

    #[test]
    fn a_truncated_node_does_not_decode() {
        let ctx = &mut Context::new();
        let (bytes, section) = encode(ctx, &node(ctx));
        assert!(decode(ctx, &bytes[..bytes.len() - 1], &section).is_err());
        assert!(
            decode(ctx, &[0xff, 0xff, 0x03], &section).is_err(),
            "unknown attribute bits"
        );
    }
}
