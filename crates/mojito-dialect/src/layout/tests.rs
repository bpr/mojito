use super::*;
use crate::types::{import_type, import_types};
use mojito_native_core::target::Triple;
use mojito_types::origin::{Mutability, Origin};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    AddressSpaceSlot, SimdDtype, SimdWidth, Ty, TyKind, canonical_simd_ty, kgen_simd_ty,
};
use pliron::printable::Printable;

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
        fixture.declare("Bool", &[kgen_simd_ty(Dtype::Bool, 1)]);
        fixture
    }

    fn declare(&mut self, name: &str, fields: &[Ty]) {
        let fields = self.types(fields);
        self.structs.insert(name.to_string(), fields);
    }

    fn types(&self, types: &[Ty]) -> Vec<TypeHandle> {
        import_types(&self.ctx, types).expect("the types have dialect types")
    }

    fn cx(&self) -> LayoutCx<'_> {
        LayoutCx {
            target: &self.target,
            structs: &self.structs,
        }
    }

    fn layout_of(&self, ty: &Ty) -> Result<Layout, LayoutError> {
        let ty = import_type(&self.ctx, ty)
            .map_err(|error| LayoutError::Unsupported(error.disp(&self.ctx).to_string()))?;
        self.cx().layout_of(&self.ctx, ty)
    }

    fn struct_layout(&self, fields: &[Ty]) -> Result<StructLayout, LayoutError> {
        self.cx().struct_layout(&self.ctx, &self.types(fields))
    }

    fn outcome_layout(&self, ok: &Ty) -> Result<StructLayout, LayoutError> {
        let ok = import_type(&self.ctx, ok).expect("the ok payload has a dialect type");
        self.cx().outcome_layout(&self.ctx, ok)
    }

    fn variant_layout(&self, alternatives: &[Ty]) -> Result<VariantLayout, LayoutError> {
        self.cx()
            .variant_layout(&self.ctx, &self.types(alternatives))
    }
}

fn layout_of(ty: &Ty) -> Result<Layout, LayoutError> {
    Fixture::new().layout_of(ty)
}

#[test]
fn scalar_layouts() {
    assert_eq!(layout_of(&Ty::int()), Ok(Layout::new(8, 8)));
    assert_eq!(layout_of(&Ty::uint()), Ok(Layout::new(8, 8)));
    assert_eq!(layout_of(&Ty::float64()), Ok(Layout::new(8, 8)));
    assert_eq!(layout_of(&Ty::bool()), Ok(Layout::new(1, 1)));
    assert_eq!(layout_of(&Ty::none()), Ok(Layout::ZERO));
}

#[test]
fn width_one_simd_scalars_store_at_lane_width() {
    let scalar = |dtype| Ty::simd(SimdDtype::Known(dtype), SimdWidth::Known(1));
    assert_eq!(layout_of(&scalar(Dtype::Int8)), Ok(Layout::new(1, 1)));
    assert_eq!(layout_of(&scalar(Dtype::UInt8)), Ok(Layout::new(1, 1)));
    assert_eq!(layout_of(&scalar(Dtype::Int16)), Ok(Layout::new(2, 2)));
    assert_eq!(layout_of(&scalar(Dtype::UInt16)), Ok(Layout::new(2, 2)));
    assert_eq!(layout_of(&scalar(Dtype::Float16)), Ok(Layout::new(2, 2)));
    assert_eq!(layout_of(&scalar(Dtype::Int32)), Ok(Layout::new(4, 4)));
    assert_eq!(layout_of(&scalar(Dtype::UInt32)), Ok(Layout::new(4, 4)));
    assert_eq!(layout_of(&scalar(Dtype::Float32)), Ok(Layout::new(4, 4)));
    assert_eq!(layout_of(&scalar(Dtype::Int64)), Ok(Layout::new(8, 8)));
    assert_eq!(layout_of(&scalar(Dtype::UInt64)), Ok(Layout::new(8, 8)));
    assert_eq!(layout_of(&scalar(Dtype::Int)), Ok(Layout::new(8, 8)));
    assert_eq!(layout_of(&scalar(Dtype::Float64)), Ok(Layout::new(8, 8)));
    // Narrow fields pad C-style like any other member.
    let fixture = Fixture::new();
    let mixed = fixture
        .struct_layout(&[scalar(Dtype::UInt8), scalar(Dtype::Int32), Ty::int()])
        .unwrap();
    assert_eq!(mixed.offsets, vec![0, 4, 8]);
    assert_eq!(mixed.layout, Layout::new(16, 8));
}

#[test]
fn multi_lane_simd_is_a_contiguous_scalar_aggregate() {
    assert_eq!(
        layout_of(&canonical_simd_ty(Dtype::Int32, 4)),
        Ok(Layout::new(16, 4))
    );
    assert_eq!(
        layout_of(&canonical_simd_ty(Dtype::Float64, 3)),
        Ok(Layout::new(24, 8))
    );
}

#[test]
fn numeric_literals_are_zero_sized() {
    assert_eq!(layout_of(&Ty::int_literal_of(&0.into())), Ok(Layout::ZERO));
    assert_eq!(
        layout_of(&Ty::float_literal_of(
            &mojito_common::literal::FloatLiteral::from_int(&0.into())
        )),
        Ok(Layout::ZERO)
    );
}

#[test]
fn descriptor_and_pointer_layouts() {
    // A string literal is upstream's field-less struct; the
    // `!kgen.string` its `value` parameter is keeps the descriptor.
    assert_eq!(layout_of(&Ty::string_literal_of("s")), Ok(Layout::ZERO));
    assert_eq!(
        layout_of(&Ty::new(TyKind::KgenString)),
        Ok(Layout::new(16, 8))
    );
    let pointer = Ty::pointer(
        Ty::int(),
        Origin::Static,
        &Mutability::Immutable,
        AddressSpaceSlot::GENERIC,
    );
    assert_eq!(layout_of(&pointer), Ok(Layout::new(8, 8)));
    // A pointer takes its address space's data-layout entry: x86-64's
    // `p270` is 32-bit, `AddressSpace.shared` the default 64.
    let in_space = |space| {
        Ty::pointer(
            Ty::int(),
            Origin::Static,
            &Mutability::Immutable,
            AddressSpaceSlot::Known(space),
        )
    };
    assert_eq!(layout_of(&in_space(270)), Ok(Layout::new(4, 4)));
    assert_eq!(layout_of(&in_space(3)), Ok(Layout::new(8, 8)));
    // A reference pack is one address per element, whatever each holds.
    let pack = Ty::new(TyKind::LitRefPack {
        elements: vec![Ty::bool(), Ty::string_literal_of("s"), Ty::int()],
        origin: Origin::Static,
        mutability: Mutability::Immutable,
    });
    assert_eq!(layout_of(&pack), Ok(Layout::new(24, 8)));
}

#[test]
fn tuples_pad_c_style_in_declaration_order() {
    // { i1, i64, i1 }: offsets 0, 8, 16; size pads to 24.
    let fixture = Fixture::new();
    let layout = fixture
        .struct_layout(&[Ty::bool(), Ty::int(), Ty::bool()])
        .unwrap();
    assert_eq!(layout.offsets, vec![0, 8, 16]);
    assert_eq!(layout.layout, Layout::new(24, 8));
    // Declaration order is preserved even when reordering would pack
    // tighter: { i1, i1, i64 } is 16 bytes, not 24.
    let packed = fixture
        .struct_layout(&[Ty::bool(), Ty::bool(), Ty::int()])
        .unwrap();
    assert_eq!(packed.offsets, vec![0, 1, 8]);
    assert_eq!(packed.layout, Layout::new(16, 8));
    assert_eq!(
        layout_of(&Ty::new(TyKind::Tuple(vec![
            Ty::bool(),
            Ty::int(),
            Ty::bool()
        ]))),
        Ok(Layout::new(24, 8))
    );
}

#[test]
fn empty_and_zero_sized_aggregates() {
    assert_eq!(layout_of(&Ty::new(TyKind::Tuple(vec![]))), Ok(Layout::ZERO));
    assert_eq!(
        layout_of(&Ty::new(TyKind::Tuple(vec![Ty::none(), Ty::none()]))),
        Ok(Layout::ZERO)
    );
    // A ZST field takes no space and forces no padding.
    assert_eq!(
        layout_of(&Ty::new(TyKind::Tuple(vec![Ty::none(), Ty::bool()]))),
        Ok(Layout::new(1, 1))
    );
}

#[test]
fn nominal_structs_resolve_through_the_field_index() {
    let mut fixture = Fixture::new();
    fixture.declare("Pair", &[Ty::int(), Ty::bool()]);
    assert_eq!(
        fixture.layout_of(&Ty::new(TyKind::Struct(SymbolRef::new("Pair"), vec![]))),
        Ok(Layout::new(16, 8))
    );
    let missing = fixture.layout_of(&Ty::new(TyKind::Struct(SymbolRef::new("Absent"), vec![])));
    assert!(matches!(missing, Err(LayoutError::Unsupported(_))));
}

#[test]
fn outcome_is_tag_ok_err_by_ordinary_aggregate_rules() {
    let fixture = Fixture::new();
    // { tag: u32, ok: Int, err: MjError }: tag 0, ok 8, err 16; 40/8.
    let int = fixture.outcome_layout(&Ty::int()).unwrap();
    assert_eq!(int.offsets, vec![0, 8, 16]);
    assert_eq!(int.layout, Layout::new(40, 8));
    // A None return is a zero-sized ok payload: err right after the tag's
    // padding — { tag, err } at offsets 0 and 8; 32/8.
    let none = fixture.outcome_layout(&Ty::none()).unwrap();
    assert_eq!(none.offsets, vec![0, 4, 8]);
    assert_eq!(none.layout, Layout::new(32, 8));
    // Bool packs into the tag's padding.
    let boolean = fixture.outcome_layout(&Ty::bool()).unwrap();
    assert_eq!(boolean.offsets, vec![0, 4, 8]);
    assert_eq!(boolean.layout, Layout::new(32, 8));
    // The ok payload of an unrepresentable type rejects like any layout.
    assert!(matches!(
        fixture.outcome_layout(&Ty::never()),
        Err(LayoutError::Unsupported(_))
    ));
}

#[test]
fn variant_is_tag_plus_aligned_payload_overlay() {
    let fixture = Fixture::new();
    // Variant[Int, Bool]: tag at 0, payload at 8, size 16, align 8.
    let variant = fixture.variant_layout(&[Ty::int(), Ty::bool()]).unwrap();
    assert_eq!(variant.payload_offset, 8);
    assert_eq!(variant.layout, Layout::new(16, 8));
    // Variant[Bool]: payload aligns 1, so it sits right after the tag.
    let small = fixture.variant_layout(&[Ty::bool()]).unwrap();
    assert_eq!(small.payload_offset, 4);
    assert_eq!(small.layout, Layout::new(8, 4));
}

/// Layout is asked only of a concrete type: a type parameter, an
/// inference hole, `Self`, a vector over a symbolic width, and a struct
/// over a symbolic argument are each the one symbolic refusal, before any
/// per-form rule.
#[test]
fn layout_symbolic_types_are_refused() {
    use mojito_types::param_expr::{MetaTy, ParamContext, ParamId, ParamRef};
    let context = ParamContext::detached();
    let width = context.decl_ref(ParamId::new("f", 0), "n", MetaTy::int());
    let binder = ParamRef {
        id: ParamId::new("f", 1),
        name: "T".into(),
    };
    for ty in [
        Ty::new(TyKind::Param {
            binder,
            bounds: Vec::new(),
            callable_bound: None,
            trait_param: None,
        }),
        Ty::new(TyKind::Infer),
        Ty::new(TyKind::SelfType),
        Ty::simd(
            SimdDtype::Known(Dtype::Int32),
            SimdWidth::Expr(
                mojito_types::types::simd_length_converted(
                    &mojito_types::param_expr::ParamContext::detached(),
                    "SIMDLength.__init__$ov$Int",
                    &width,
                )
                .expect("an Int converts"),
            ),
        ),
        Ty::new(TyKind::Struct(
            SymbolRef::new("Buf"),
            vec![mojito_types::types::TyArg::expr(width)],
        )),
    ] {
        assert!(
            matches!(layout_of(&ty), Err(LayoutError::Symbolic(_))),
            "{ty} should be refused as symbolic"
        );
    }
}

#[test]
fn unrepresentable_types_reject_loudly() {
    for ty in [
        TyKind::Never,
        TyKind::ComptimeList(Ty::int()),
        TyKind::VariadicPack(Ty::int()),
    ]
    .map(Ty::new)
    {
        assert!(
            matches!(layout_of(&ty), Err(LayoutError::Unsupported(_))),
            "{ty} should have no layout"
        );
    }
}
