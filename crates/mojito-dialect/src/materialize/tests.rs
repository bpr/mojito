use super::*;
use crate::kgen::param::value::import_value;
use crate::layout::StructFieldIndex;
use crate::types::{import_type, import_types};
use mojito_native_core::target::{NativeTarget, Triple};
use mojito_types::ct::CtValue;
use mojito_types::origin::{Mutability, Origin};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind, kgen_simd_ty};

/// The layout of a program beside the context its types are in.
struct Program<'a> {
    ctx: &'a Context,
    layout: LayoutCx<'a>,
}

impl Program<'_> {
    fn materialize(&self, value: &CtValue, ty: &Ty) -> Result<Image, MaterializeError> {
        let value = import_value(self.ctx, value).expect("the value has a dialect value");
        let ty = import_type(self.ctx, ty).expect("the type has a dialect type");
        materialize(self.ctx, self.layout, &value, ty)
    }
}

/// Run `run` over the layout of a program declaring `Bool` and `extra`.
fn with_cx<R>(extra: &[(&str, Vec<Ty>)], run: impl FnOnce(Program<'_>) -> R) -> R {
    let ctx = Context::new();
    let mut structs = StructFieldIndex::default();
    let bool_fields = vec![kgen_simd_ty(Dtype::Bool, 1)];
    for (name, fields) in std::iter::once(&("Bool", bool_fields)).chain(extra) {
        let fields = import_types(&ctx, fields).expect("the fields have dialect types");
        structs.insert((*name).to_string(), fields);
    }
    let target = NativeTarget::new(Triple::X86_64UnknownLinuxGnu);
    let layout = LayoutCx {
        target: &target,
        structs: &structs,
    };
    run(Program { ctx: &ctx, layout })
}

fn named(name: &str) -> Ty {
    Ty::new(TyKind::Struct(SymbolRef::new(name), vec![]))
}

#[test]
fn a_struct_lays_its_fields_out_with_padding_holding_no_value() {
    with_cx(&[("P", vec![Ty::bool(), Ty::int()])], |cx| {
        let value = CtValue::Struct {
            name: SymbolRef::new("P"),
            fields: vec![
                ("a".into(), CtValue::Bool(true)),
                ("b".into(), CtValue::Int(-2)),
            ],
        };
        let image = cx.materialize(&value, &named("P")).unwrap();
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
                &CtValue::KgenString("abc".into()),
                &Ty::new(TyKind::KgenString),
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
    with_cx(&[("Box", vec![pointer(Ty::int())])], |cx| {
        let memory = vec![Some(CtValue::Int(4)), None];
        let boxed = CtValue::Struct {
            name: SymbolRef::new("Box"),
            fields: vec![(
                "p".into(),
                CtValue::Pointer {
                    memory: Some(memory),
                    offset: 1,
                },
            )],
        };
        let image = cx.materialize(&boxed, &named("Box")).unwrap();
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
            Some(CtValue::Simd {
                dtype: Dtype::UInt8,
                lanes: vec![CtLane::Int(i128::from(b))],
            })
        };
        let literal = CtValue::Pointer {
            memory: Some(vec![byte(b'h'), byte(b'i')]),
            offset: 0,
        };
        let text = cx
            .materialize(
                &literal,
                &pointer(mojito_types::types::canonical_simd_ty(Dtype::UInt8, 1)),
            )
            .unwrap();
        assert_eq!(text.relocations[0].target, Target::Text(b"hi".to_vec()));
    });
}

#[test]
fn an_untracked_pointer_owns_its_memory() {
    let owned = Ty::pointer(
        Ty::int(),
        Origin::Untracked { mutable: true },
        &Mutability::Mutable,
        AddressSpaceSlot::GENERIC,
    );
    with_cx(&[], |cx| {
        let storage = CtValue::Pointer {
            memory: Some(vec![Some(CtValue::Int(4))]),
            offset: 0,
        };
        let image = cx.materialize(&storage, &owned).unwrap();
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
        let ty = Ty::new(TyKind::Variant(vec![Ty::bool(), Ty::int()]));
        let value = CtValue::Variant {
            alternatives: vec![Ty::bool(), Ty::int()],
            index: 1,
            payload: Some(Box::new(CtValue::Int(7))),
        };
        let image = cx.materialize(&value, &ty).unwrap();
        assert_eq!(&image.bytes[..4], &1u32.to_le_bytes());
        assert_eq!(&image.bytes[8..], &7i64.to_le_bytes());
    });
}

fn pointer(element: Ty) -> Ty {
    Ty::pointer(
        element,
        Origin::Static,
        &Mutability::Immutable,
        AddressSpaceSlot::GENERIC,
    )
}
