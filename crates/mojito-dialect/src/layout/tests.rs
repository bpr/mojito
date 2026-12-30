use super::*;
use mojito_native_core::target::Triple;

use crate::display::{ParameterType, source};
use crate::kgen::types::{
    NeverType, NoneType, ParamType, ParamTypeBody, SimdDtypeSlot, SimdWidthSlot, StringType,
};
use crate::lit::application::{pointer_over, simd, vector};
use crate::lit::origin::static_at;
use crate::lit::types::{RefPackType, RefType};
use crate::mojito::{ComptimeListType, InferType, VariadicPackType};
use crate::named_types;
use crate::samples::{applied, binder, length_of, literal, plain, read, storage, type_read};
use crate::types::{PayloadAddressSpace, PayloadDtype, PayloadTyArg};

/// A context, a target, and the fields of the structs a test declares.
struct Fixture {
    ctx: Context,
    target: NativeTarget,
    structs: StructFieldIndex,
}

impl Fixture {
    /// The field index every program holds: `Bool` is the declared struct
    /// over its `!kgen.scalar<bool>` storage.
    fn new() -> Self {
        let mut fixture = Self {
            ctx: Context::new(),
            target: NativeTarget::new(Triple::X86_64UnknownLinuxGnu),
            structs: StructFieldIndex::default(),
        };
        fixture.declare("Bool", |ctx| vec![storage(ctx, Dtype::Bool, 1)]);
        fixture
    }

    fn declare(&mut self, name: &str, fields: impl Fn(&Context) -> Vec<TypeHandle>) {
        let fields = fields(&self.ctx);
        self.structs.insert(name.to_string(), fields);
    }

    fn cx(&self) -> LayoutCx<'_> {
        LayoutCx {
            target: &self.target,
            structs: &self.structs,
        }
    }

    fn layout_of(&self, ty: impl Fn(&Context) -> TypeHandle) -> Result<Layout, LayoutError> {
        self.cx().layout_of(&self.ctx, ty(&self.ctx))
    }

    /// The layout of a struct whose fields are the types `fields` name.
    fn struct_layout(&self, fields: &[Named]) -> Result<StructLayout, LayoutError> {
        self.cx().struct_layout(&self.ctx, &self.types(fields))
    }

    fn outcome_layout(&self, ok: Named) -> Result<StructLayout, LayoutError> {
        self.cx().outcome_layout(&self.ctx, ok(&self.ctx))
    }

    fn variant_layout(&self, alternatives: &[Named]) -> Result<VariantLayout, LayoutError> {
        self.cx()
            .variant_layout(&self.ctx, &self.types(alternatives))
    }

    fn types(&self, types: &[Named]) -> Vec<TypeHandle> {
        types.iter().map(|ty| ty(&self.ctx)).collect()
    }
}

/// A type by its constructor.
type Named = fn(&Context) -> TypeHandle;

fn layout_of(ty: impl Fn(&Context) -> TypeHandle) -> Result<Layout, LayoutError> {
    Fixture::new().layout_of(ty)
}

/// The layout of a literal struct of the types `elements` name.
fn tuple(elements: &[Named]) -> Result<Layout, LayoutError> {
    layout_of(|ctx| literal(ctx, elements.iter().map(|ty| ty(ctx)).collect()))
}

fn none(ctx: &Context) -> TypeHandle {
    NoneType::get(ctx).into()
}

#[test]
fn scalar_layouts() {
    assert_eq!(layout_of(named_types::int), Ok(Layout::new(8, 8)));
    assert_eq!(layout_of(named_types::uint), Ok(Layout::new(8, 8)));
    assert_eq!(layout_of(named_types::float64), Ok(Layout::new(8, 8)));
    assert_eq!(layout_of(named_types::bool), Ok(Layout::new(1, 1)));
    assert_eq!(layout_of(none), Ok(Layout::ZERO));
}

#[test]
fn width_one_simd_scalars_store_at_lane_width() {
    let scalar = |dtype| move |ctx: &Context| simd(ctx, dtype, 1);
    assert_eq!(layout_of(scalar(Dtype::Int8)), Ok(Layout::new(1, 1)));
    assert_eq!(layout_of(scalar(Dtype::UInt8)), Ok(Layout::new(1, 1)));
    assert_eq!(layout_of(scalar(Dtype::Int16)), Ok(Layout::new(2, 2)));
    assert_eq!(layout_of(scalar(Dtype::UInt16)), Ok(Layout::new(2, 2)));
    assert_eq!(layout_of(scalar(Dtype::Float16)), Ok(Layout::new(2, 2)));
    assert_eq!(layout_of(scalar(Dtype::Int32)), Ok(Layout::new(4, 4)));
    assert_eq!(layout_of(scalar(Dtype::UInt32)), Ok(Layout::new(4, 4)));
    assert_eq!(layout_of(scalar(Dtype::Float32)), Ok(Layout::new(4, 4)));
    assert_eq!(layout_of(scalar(Dtype::Int64)), Ok(Layout::new(8, 8)));
    assert_eq!(layout_of(scalar(Dtype::UInt64)), Ok(Layout::new(8, 8)));
    assert_eq!(layout_of(scalar(Dtype::Int)), Ok(Layout::new(8, 8)));
    assert_eq!(layout_of(scalar(Dtype::Float64)), Ok(Layout::new(8, 8)));
    // Narrow fields pad C-style like any other member.
    let fixture = Fixture::new();
    let mixed = fixture
        .struct_layout(&[
            |ctx| simd(ctx, Dtype::UInt8, 1),
            |ctx| simd(ctx, Dtype::Int32, 1),
            named_types::int,
        ])
        .unwrap();
    assert_eq!(mixed.offsets, vec![0, 4, 8]);
    assert_eq!(mixed.layout, Layout::new(16, 8));
}

#[test]
fn multi_lane_simd_is_a_contiguous_scalar_aggregate() {
    assert_eq!(
        layout_of(|ctx| simd(ctx, Dtype::Int32, 4)),
        Ok(Layout::new(16, 4))
    );
    assert_eq!(
        layout_of(|ctx| simd(ctx, Dtype::Float64, 3)),
        Ok(Layout::new(24, 8))
    );
}

#[test]
fn numeric_literals_are_zero_sized() {
    assert_eq!(
        layout_of(|ctx| named_types::int_literal_of(ctx, "0".to_string())),
        Ok(Layout::ZERO)
    );
    assert_eq!(
        layout_of(|ctx| named_types::float_literal_of(ctx, "0".to_string())),
        Ok(Layout::ZERO)
    );
}

#[test]
fn descriptor_and_pointer_layouts() {
    // A string literal is upstream's field-less struct; the
    // `!kgen.string` its `value` parameter is keeps the descriptor.
    assert_eq!(
        layout_of(|ctx| named_types::string_literal_of(ctx, "s".to_string())),
        Ok(Layout::ZERO)
    );
    assert_eq!(
        layout_of(|ctx| StringType::get(ctx).into()),
        Ok(Layout::new(16, 8))
    );
    // A pointer takes its address space's data-layout entry: x86-64's
    // `p270` is 32-bit, `AddressSpace.shared` the default 64.
    let in_space = |space: PayloadAddressSpace| {
        move |ctx: &Context| {
            let held = RefType {
                referent: named_types::int(ctx),
                origin: static_at(ctx, false),
                address_space: space.clone(),
            };
            pointer_over(ctx, &held).expect("a pointer")
        }
    };
    for (space, layout) in [
        (PayloadAddressSpace::GENERIC, Layout::new(8, 8)),
        (PayloadAddressSpace::Known(270), Layout::new(4, 4)),
        (PayloadAddressSpace::Known(3), Layout::new(8, 8)),
    ] {
        assert_eq!(layout_of(in_space(space)), Ok(layout));
    }
    // A reference pack is one address per element, whatever each holds.
    let pack = |ctx: &Context| {
        let text = named_types::string_literal_of(ctx, "s".to_string());
        let elements = vec![named_types::bool(ctx), text, named_types::int(ctx)];
        RefPackType::get(ctx, elements, static_at(ctx, false)).into()
    };
    assert_eq!(layout_of(pack), Ok(Layout::new(24, 8)));
}

#[test]
fn tuples_pad_c_style_in_declaration_order() {
    // { i1, i64, i1 }: offsets 0, 8, 16; size pads to 24.
    let fixture = Fixture::new();
    let layout = fixture
        .struct_layout(&[named_types::bool, named_types::int, named_types::bool])
        .unwrap();
    assert_eq!(layout.offsets, vec![0, 8, 16]);
    assert_eq!(layout.layout, Layout::new(24, 8));
    // Declaration order is preserved even when reordering would pack
    // tighter: { i1, i1, i64 } is 16 bytes, not 24.
    let packed = fixture
        .struct_layout(&[named_types::bool, named_types::bool, named_types::int])
        .unwrap();
    assert_eq!(packed.offsets, vec![0, 1, 8]);
    assert_eq!(packed.layout, Layout::new(16, 8));
    assert_eq!(
        tuple(&[named_types::bool, named_types::int, named_types::bool]),
        Ok(Layout::new(24, 8))
    );
}

#[test]
fn empty_and_zero_sized_aggregates() {
    assert_eq!(tuple(&[]), Ok(Layout::ZERO));
    assert_eq!(tuple(&[none, none]), Ok(Layout::ZERO));
    // A ZST field takes no space and forces no padding.
    assert_eq!(tuple(&[none, named_types::bool]), Ok(Layout::new(1, 1)));
}

#[test]
fn nominal_structs_resolve_through_the_field_index() {
    let mut fixture = Fixture::new();
    fixture.declare("Pair", |ctx| {
        vec![named_types::int(ctx), named_types::bool(ctx)]
    });
    assert_eq!(
        fixture.layout_of(|ctx| plain(ctx, "Pair")),
        Ok(Layout::new(16, 8))
    );
    let missing = fixture.layout_of(|ctx| plain(ctx, "Absent"));
    assert!(matches!(missing, Err(LayoutError::Unsupported(_))));
}

#[test]
fn outcome_is_tag_ok_err_by_ordinary_aggregate_rules() {
    let fixture = Fixture::new();
    // { tag: u32, ok: Int, err: MjError }: tag 0, ok 8, err 16; 40/8.
    let int = fixture.outcome_layout(named_types::int).unwrap();
    assert_eq!(int.offsets, vec![0, 8, 16]);
    assert_eq!(int.layout, Layout::new(40, 8));
    // A None return is a zero-sized ok payload: err right after the tag's
    // padding — { tag, err } at offsets 0 and 8; 32/8.
    let none = fixture.outcome_layout(none).unwrap();
    assert_eq!(none.offsets, vec![0, 4, 8]);
    assert_eq!(none.layout, Layout::new(32, 8));
    // Bool packs into the tag's padding.
    let boolean = fixture.outcome_layout(named_types::bool).unwrap();
    assert_eq!(boolean.offsets, vec![0, 4, 8]);
    assert_eq!(boolean.layout, Layout::new(32, 8));
    // The ok payload of an unrepresentable type rejects like any layout.
    assert!(matches!(
        fixture.outcome_layout(|ctx| NeverType::get(ctx).into()),
        Err(LayoutError::Unsupported(_))
    ));
}

#[test]
fn variant_is_tag_plus_aligned_payload_overlay() {
    let fixture = Fixture::new();
    // Variant[Int, Bool]: tag at 0, payload at 8, size 16, align 8.
    let variant = fixture
        .variant_layout(&[named_types::int, named_types::bool])
        .unwrap();
    assert_eq!(variant.payload_offset, 8);
    assert_eq!(variant.layout, Layout::new(16, 8));
    // Variant[Bool]: payload aligns 1, so it sits right after the tag.
    let small = fixture.variant_layout(&[named_types::bool]).unwrap();
    assert_eq!(small.payload_offset, 4);
    assert_eq!(small.layout, Layout::new(8, 4));
}

/// Layout is asked only of a concrete type: a type parameter, an
/// inference hole, `Self`, a vector over a symbolic width, and a struct
/// over a symbolic argument are each the one symbolic refusal, before any
/// per-form rule.
#[test]
fn layout_symbolic_types_are_refused() {
    let fixture = Fixture::new();
    let ctx = &fixture.ctx;
    let width = read(ctx, &binder("f", 0, "n"), named_types::int(ctx));
    let dtype = SimdDtypeSlot::Known(PayloadDtype(Dtype::Int32));
    let lanes = SimdWidthSlot::Expr(length_of(ctx, width));
    for ty in [
        type_read(ctx, &binder("f", 1, "T"), &[]),
        InferType::get(ctx).into(),
        ParamType::get(ctx, ParamTypeBody::SelfType).into(),
        vector(ctx, &dtype, &lanes).expect("a vector"),
        applied(ctx, "Buf", vec![PayloadTyArg::Val(width)]),
    ] {
        assert!(
            matches!(fixture.layout_of(|_| ty), Err(LayoutError::Symbolic(_))),
            "{} should be refused as symbolic",
            source(ctx, ParameterType(ty))
        );
    }
}

#[test]
fn unrepresentable_types_reject_loudly() {
    let fixture = Fixture::new();
    let ctx = &fixture.ctx;
    let int = named_types::int(ctx);
    for ty in [
        NeverType::get(ctx).into(),
        ComptimeListType::get(ctx, int).into(),
        VariadicPackType::get(ctx, int).into(),
    ] {
        assert!(
            matches!(fixture.layout_of(|_| ty), Err(LayoutError::Unsupported(_))),
            "{} should have no layout",
            source(ctx, ParameterType(ty))
        );
    }
}
