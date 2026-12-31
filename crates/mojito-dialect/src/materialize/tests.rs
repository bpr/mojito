use super::*;
use crate::kgen::param::value::{PayloadCell, PayloadLane, PayloadMemory, PayloadValueField};
use crate::kgen::types::{StringType, VariantType};
use crate::layout::StructFieldIndex;
use crate::lit::application::{simd, static_pointer, untracked_pointer};
use crate::named_types::{bool, int};
use crate::samples::{held, int as constant_int, plain, storage};
use crate::types::{PayloadAddressSpace, PayloadDtype};
use mojito_native_core::target::{NativeTarget, Triple};

/// The layout of a program beside the context its types are in.
struct Program<'a> {
    ctx: &'a Context,
    layout: LayoutCx<'a>,
}

impl Program<'_> {
    fn materialize(&self, value: &PayloadValue, ty: TypeHandle) -> Result<Image, MaterializeError> {
        let key = nested(self.ctx, value.clone()).expect("a value has a type");
        materialize(self.ctx, self.layout, key, ty)
    }
}

/// Run `run` over the layout of a program declaring `Bool` and `extra`.
fn with_cx<R>(extra: &[(&str, &[Field])], run: impl FnOnce(Program<'_>) -> R) -> R {
    let ctx = Context::new();
    let mut structs = StructFieldIndex::default();
    let bool_fields: (&str, &[Field]) = ("Bool", &[|ctx| storage(ctx, Dtype::Bool, 1)]);
    for (name, fields) in std::iter::once(&bool_fields).chain(extra) {
        let fields = fields.iter().map(|field| field(&ctx)).collect();
        structs.insert((*name).to_string(), fields);
    }
    let target = NativeTarget::new(Triple::X86_64UnknownLinuxGnu);
    let layout = LayoutCx {
        target: &target,
        structs: &structs,
    };
    run(Program { ctx: &ctx, layout })
}

/// A field's type by its constructor.
type Field = fn(&Context) -> TypeHandle;

/// A frozen instance of the struct `name`.
fn frozen(ctx: &Context, name: &str, fields: Vec<(&str, PayloadValue)>) -> PayloadValue {
    PayloadValue::Struct {
        name: name.to_string(),
        fields: (fields.into_iter())
            .map(|(name, value)| PayloadValueField {
                name: name.to_string(),
                value: held(ctx, value),
            })
            .collect(),
    }
}

/// The address `offset` elements into frozen memory of `cells`.
const fn address(cells: Vec<PayloadCell>, offset: i64) -> PayloadValue {
    PayloadValue::Pointer {
        memory: PayloadMemory::Slots(cells),
        offset,
    }
}

#[test]
fn a_struct_lays_its_fields_out_with_padding_holding_no_value() {
    with_cx(&[("P", &[bool, int])], |cx| {
        let fields = vec![
            ("a", PayloadValue::Bool(true)),
            ("b", PayloadValue::Int(-2)),
        ];
        let image = cx
            .materialize(&frozen(cx.ctx, "P", fields), plain(cx.ctx, "P"))
            .unwrap();
        assert_eq!(image.bytes[0], 1);
        assert_eq!(&image.bytes[8..], &(-2i64).to_le_bytes());
        assert_eq!(
            &image.init[..8],
            &[true, false, false, false, false, false, false, false]
        );
        assert_eq!(image.relocations.len(), 0);
    });
}

#[test]
fn a_kgen_string_is_a_descriptor_over_interned_text() {
    with_cx(&[], |cx| {
        let image = cx
            .materialize(
                &PayloadValue::KgenString("abc".into()),
                StringType::get(cx.ctx).into(),
            )
            .unwrap();
        assert_eq!(image.bytes.len(), 16);
        assert_eq!(&image.bytes[8..], &3u64.to_le_bytes());
        assert_eq!(
            image.relocations,
            vec![Relocation {
                offset: 0,
                target: Target::Text(b"abc".to_vec()),
                addend: 0,
            }]
        );
    });
}

#[test]
fn a_frozen_pointer_addresses_fresh_memory_or_interned_bytes() {
    with_cx(&[("Box", &[|ctx| static_pointer(ctx, int(ctx))])], |cx| {
        let memory = vec![
            PayloadCell::Written(constant_int(cx.ctx, 4)),
            PayloadCell::Empty,
        ];
        let boxed = frozen(cx.ctx, "Box", vec![("p", address(memory, 1))]);
        let image = cx.materialize(&boxed, plain(cx.ctx, "Box")).unwrap();
        let [relocation] = image.relocations.as_slice() else {
            panic!("one relocation");
        };
        assert_eq!(relocation.addend, 8);
        let Target::Memory {
            image: memory,
            align,
            borrowed,
        } = &relocation.target
        else {
            panic!("fresh memory");
        };
        assert_eq!(*align, 8);
        assert!(*borrowed);
        assert_eq!(&memory.bytes[..8], &4i64.to_le_bytes());
        assert!(!memory.init[8]);
        let byte = |b: u8| {
            let byte = PayloadValue::Simd {
                dtype: PayloadDtype(Dtype::UInt8),
                lanes: vec![PayloadLane::import(&CtLane::Int(i128::from(b)))],
            };
            PayloadCell::Written(held(cx.ctx, byte))
        };
        let literal = address(vec![byte(b'h'), byte(b'i')], 0);
        let bytes = static_pointer(cx.ctx, simd(cx.ctx, Dtype::UInt8, 1));
        let text = cx.materialize(&literal, bytes).unwrap();
        assert_eq!(text.relocations[0].target, Target::Text(b"hi".to_vec()));
    });
}

#[test]
fn an_untracked_pointer_owns_its_memory() {
    with_cx(&[], |cx| {
        let owned = untracked_pointer(cx.ctx, int(cx.ctx), &PayloadAddressSpace::GENERIC);
        let storage = address(vec![PayloadCell::Written(constant_int(cx.ctx, 4))], 0);
        let image = cx.materialize(&storage, owned).unwrap();
        assert!(matches!(
            image.relocations[0].target,
            Target::Memory {
                borrowed: false,
                ..
            }
        ));
    });
}

#[test]
fn a_variant_is_its_tag_and_payload() {
    with_cx(&[], |cx| {
        let alternatives = vec![bool(cx.ctx), int(cx.ctx)];
        let ty = VariantType::get(cx.ctx, alternatives.clone()).into();
        let value = PayloadValue::Variant {
            alternatives,
            index: 1,
            payload: vec![constant_int(cx.ctx, 7)],
        };
        let image = cx.materialize(&value, ty).unwrap();
        assert_eq!(&image.bytes[..4], &1u32.to_le_bytes());
        assert_eq!(&image.bytes[8..], &7i64.to_le_bytes());
    });
}
