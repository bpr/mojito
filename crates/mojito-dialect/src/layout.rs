//! The one native layout owner: sizes, alignments, offsets, and padding for
//! every runtime-representable type.
//!
//! A type answers for its own layout ([`DataLayoutInterface`]), as upstream's
//! types implement the interface of that name. Mojito's struct types stay
//! nominal in the concrete program, where upstream's lower to a `!kgen.struct`
//! of their fields, so a [`LayoutCx`] also says what a struct's fields are
//! ([`DeclaredFields`]).
//!
//! Rules (normative in `docs/native-abi.md`): fields lay out in declaration
//! order with C-style padding and no reordering; a zero-sized type has size 0
//! and alignment 1; `Variant` is a `u32` tag at offset 0 with the payload
//! overlay at the first payload-aligned offset; pointers and references are
//! one target pointer with origins erased. Backends consume these results —
//! they never derive layout from Rust's unspecified `repr(Rust)` or from LLVM
//! defaults.
//!
//! Width-1 SIMD scalars store at their lane width ([`lane_layout`]); the
//! numeric literal types are field-less (zero-sized) and `StringLiteral`
//! stores as the borrowed descriptor. A type with no native representation,
//! such as `Never` or a compile-time list, implements no interface and is
//! refused with [`LayoutError::Unsupported`], so backends surface a contextual
//! diagnostic instead of guessing.

use std::borrow::Cow;

use pliron::builtin::ops::ModuleOp;
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::Context;
use pliron::derive::type_interface;
use pliron::result::Result as PlironResult;
use pliron::r#type::{Type, TypeHandle, type_cast};
use pliron::utils::table::HMap;

use mojito_ast::ast::Dtype;
use mojito_native_core::layout::align_up;
use mojito_native_core::target::NativeTarget;

use crate::display::{known_space, source};
use crate::kgen::module::struct_decls;
use crate::kgen::param::domain::{known_dtype, known_width, literal_slot};
use crate::kgen::types::{
    DTypeType, FuncType, GeneratorType, NoneType, PointerType, SimdDtypeSlot, SimdType, StringType,
    StructType, VariantType,
};
use crate::kgen::utils::{function, is_elaborated_parametric};
use crate::lit::types::{self as lit, RefPackType, RefType};
use crate::mojito::{IndexType, RuntimePackType};
use crate::pop::memory::pointer_struct;
use crate::pop::types::{ArraySizeSlot, ArrayType};
use crate::registration::register_type_interfaces;
use crate::type_facts::{simd_storage, tuple_elements};
use crate::types::{PayloadAddressSpace, dyn_cast};

pub use mojito_native_core::layout::{Layout, StructLayout, compose};

/// A tagged-union layout: `u32` tag at offset 0, every alternative's payload
/// overlaid at `payload_offset`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VariantLayout {
    pub layout: Layout,
    pub payload_offset: u64,
}

/// A type that answers for its own native layout: upstream's
/// `DataLayoutInterface`, whose `getTypeSize` and `getTypeAlign` this is.
#[type_interface]
pub trait DataLayoutInterface {
    /// The layout of a value of this closed type, whose parts `cx` lays out.
    ///
    /// # Errors
    ///
    /// A type the native ABI lays out in no way, itself or within it.
    fn data_layout(&self, ctx: &Context, cx: LayoutCx<'_>) -> Result<Layout, LayoutError>;

    fn verify(_ty: &dyn Type, _ctx: &Context) -> PlironResult<()>
    where
        Self: Sized,
    {
        Ok(())
    }
}

/// What the fields of a declared struct are.
pub trait DeclaredFields {
    /// The field types of the struct application `ty`, in declaration order;
    /// `None` for one no declaration is of.
    ///
    /// # Errors
    ///
    /// A declaration whose fields `ty` does not close.
    fn declared_fields(
        &self,
        ctx: &Context,
        ty: TypeHandle,
    ) -> Result<Option<Cow<'_, [TypeHandle]>>, LayoutError>;
}

/// Fields of every nominal struct in a program, keyed by the specialized
/// struct name (struct identity is the name; generic structs are already
/// monomorphized below the waist).
#[derive(Debug, Clone, Default)]
pub struct StructFieldIndex {
    fields: HMap<String, Vec<TypeHandle>>,
    names: HMap<String, Vec<String>>,
}

impl StructFieldIndex {
    /// The fields of every struct `module` declares.
    ///
    /// # Errors
    ///
    /// As [`struct_decls`].
    pub fn of(ctx: &Context, module: ModuleOp) -> PlironResult<Self> {
        let mut index = Self::default();
        for (name, declaration) in struct_decls(ctx, module)? {
            let (names, types) = declaration.fields(ctx).into_iter().unzip();
            index.names.insert(name.clone(), names);
            index.insert(name, types);
        }
        Ok(index)
    }

    pub fn insert(&mut self, name: String, field_types: Vec<TypeHandle>) {
        self.fields.insert(name, field_types);
    }

    pub fn get(&self, name: &str) -> Option<&[TypeHandle]> {
        self.fields.get(name).map(Vec::as_slice)
    }

    /// The field names of the struct `name` a module declares ([`Self::of`]),
    /// in declaration order.
    pub fn names(&self, name: &str) -> Option<&[String]> {
        self.names.get(name).map(Vec::as_slice)
    }
}

impl DeclaredFields for StructFieldIndex {
    fn declared_fields(
        &self,
        ctx: &Context,
        ty: TypeHandle,
    ) -> Result<Option<Cow<'_, [TypeHandle]>>, LayoutError> {
        Ok(dyn_cast::<lit::StructType>(ctx, ty)
            .and_then(|applied| self.get(&applied.symbol))
            .map(Cow::Borrowed))
    }
}

/// Layout computation context: the target (for pointer size) plus the fields
/// of the structs of the program being lowered.
#[derive(Clone, Copy)]
pub struct LayoutCx<'a> {
    pub target: &'a NativeTarget,
    pub structs: &'a dyn DeclaredFields,
}

impl LayoutCx<'_> {
    /// The layout of one type ([`DataLayoutInterface`]).
    ///
    /// Layout is asked only of an elaborated type: a symbolic one has no
    /// runtime identity until an instantiation substitutes it, while an
    /// instance keyed by a closed application is concrete, as the pin's
    /// `#kgen.apply` parameter attribute is.
    pub fn layout_of(self, ctx: &Context, ty: TypeHandle) -> Result<Layout, LayoutError> {
        if is_elaborated_parametric(ctx, ty) {
            return Err(symbolic(ctx, ty));
        }
        let held = ty.deref(ctx);
        type_cast::<dyn DataLayoutInterface>(&*held).map_or_else(
            || Err(no_layout(ctx, ty)),
            |laid_out| laid_out.data_layout(ctx, self),
        )
    }

    /// C-style aggregate layout of `fields` in declaration order.
    pub fn struct_layout(
        self,
        ctx: &Context,
        fields: &[TypeHandle],
    ) -> Result<StructLayout, LayoutError> {
        let laid = fields
            .iter()
            .map(|field| self.layout_of(ctx, *field))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(compose(&laid))
    }

    /// Tagged success/error outcome of a raising function:
    /// `{ tag: u32, ok: T, err: MjError }` composed by the ordinary aggregate
    /// rules (normative in `docs/native-abi.md`). The returned offsets are
    /// `[tag, ok, err]`; a `None` return contributes a zero-sized ok payload.
    pub fn outcome_layout(
        self,
        ctx: &Context,
        ok: TypeHandle,
    ) -> Result<StructLayout, LayoutError> {
        Ok(compose(&[
            Layout::new(4, 4),
            self.layout_of(ctx, ok)?,
            self.mj_error(),
        ]))
    }

    /// Tagged-union layout: `u32` tag at offset 0, payload overlay sized and
    /// aligned to the widest alternative.
    pub fn variant_layout(
        self,
        ctx: &Context,
        alternatives: &[TypeHandle],
    ) -> Result<VariantLayout, LayoutError> {
        let mut payload = Layout::ZERO;
        for alternative in alternatives {
            let layout = self.layout_of(ctx, *alternative)?;
            payload.size = payload.size.max(layout.size);
            payload.align = payload.align.max(layout.align);
        }
        let tag = Layout::new(4, 4);
        let align = tag.align.max(payload.align);
        let payload_offset = align_up(tag.size, payload.align);
        Ok(VariantLayout {
            layout: Layout::new(align_up(payload_offset + payload.size, align), align),
            payload_offset,
        })
    }

    /// The runtime's `MjString { data: ptr, size: i64, cap: i64 }`.
    pub fn mj_string(self) -> Layout {
        compose(&[self.pointer(), Layout::new(8, 8), Layout::new(8, 8)]).layout
    }

    /// The runtime's `MjError { message: MjString }`.
    fn mj_error(self) -> Layout {
        compose(&[self.mj_string()]).layout
    }

    /// The layout of `ty`, a pointer in the address space `space`, by the
    /// data layout's entry for it; a space only an instantiation can close has
    /// no layout.
    fn pointer_in(
        self,
        ctx: &Context,
        ty: TypeHandle,
        space: &PayloadAddressSpace,
    ) -> Result<Layout, LayoutError> {
        let space = known_space(ctx, space).ok_or_else(|| symbolic(ctx, ty))?;
        let triple = self.target.triple;
        Ok(Layout::new(
            triple.pointer_size_in(space),
            triple.pointer_align_in(space),
        ))
    }

    const fn pointer(self) -> Layout {
        Layout::new(
            self.target.triple.pointer_size(),
            self.target.triple.pointer_align(),
        )
    }
}

/// A layout the native ABI does not define (yet), or one asked of a type
/// only an instantiation can close. Backends must reject the construct with
/// a contextual diagnostic; they must not guess.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutError {
    Unsupported(String),
    /// The type still names a parameter; layout is asked only of a concrete
    /// type.
    Symbolic(String),
}

impl std::fmt::Display for LayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported(message) => write!(f, "{message}"),
            Self::Symbolic(ty) => write!(f, "a symbolic type has no layout: {ty}"),
        }
    }
}

/// The storage layout of one SIMD lane — equally, of the width-1 scalar alias
/// (`Int8`, `UInt32`, `Float16`, …): the lane's natural width and alignment.
pub const fn lane_layout(dtype: Dtype) -> Layout {
    match dtype {
        Dtype::Int8
        | Dtype::UInt8
        | Dtype::Bool
        | Dtype::UInt1
        | Dtype::UInt2
        | Dtype::UInt4
        | Dtype::Float4E2M1Fn
        | Dtype::Float6E2M3Fn
        | Dtype::Float6E3M2Fn
        | Dtype::Float8E8M0Fnu
        | Dtype::Float8E3M4
        | Dtype::Float8E4M3Fn
        | Dtype::Float8E4M3Fnuz
        | Dtype::Float8E5M2
        | Dtype::Float8E5M2Fnuz => Layout::new(1, 1),
        Dtype::Int16 | Dtype::UInt16 | Dtype::Float16 | Dtype::BFloat16 => Layout::new(2, 2),
        Dtype::Int32 | Dtype::UInt32 | Dtype::Float32 => Layout::new(4, 4),
        Dtype::Int | Dtype::UInt | Dtype::Int64 | Dtype::UInt64 | Dtype::Float64 => {
            Layout::new(8, 8)
        }
        Dtype::Int128 | Dtype::UInt128 => Layout::new(16, 16),
        Dtype::Int256 | Dtype::UInt256 => Layout::new(32, 32),
    }
}

impl DataLayoutInterface for IndexType {
    fn data_layout(&self, _: &Context, _: LayoutCx<'_>) -> Result<Layout, LayoutError> {
        Ok(Layout::new(8, 8))
    }
}

/// An `i1` or a `ui8`, the builtin integers a value has below the waist.
impl DataLayoutInterface for IntegerType {
    fn data_layout(&self, ctx: &Context, _: LayoutCx<'_>) -> Result<Layout, LayoutError> {
        match (self.width(), self.signedness()) {
            (1, Signedness::Signless) | (8, Signedness::Unsigned) => Ok(Layout::new(1, 1)),
            _ => Err(no_layout(ctx, self.get_self_handle(ctx))),
        }
    }
}

/// A `DType` is its one-byte upstream code.
impl DataLayoutInterface for DTypeType {
    fn data_layout(&self, _: &Context, _: LayoutCx<'_>) -> Result<Layout, LayoutError> {
        Ok(Layout::new(1, 1))
    }
}

impl DataLayoutInterface for NoneType {
    fn data_layout(&self, _: &Context, _: LayoutCx<'_>) -> Result<Layout, LayoutError> {
        Ok(Layout::ZERO)
    }
}

/// A `!kgen.string` is the borrowed descriptor `{ data: ptr, len: u64 }`
/// (`MjStrDesc` in the runtime contract), as KGEN lowers one to its address
/// and size.
impl DataLayoutInterface for StringType {
    fn data_layout(&self, _: &Context, cx: LayoutCx<'_>) -> Result<Layout, LayoutError> {
        Ok(compose(&[cx.pointer(), Layout::new(8, 8)]).layout)
    }
}

/// A vector is its lanes, one after another: those of its dtype, or one
/// pointer each for a vector of addresses.
impl DataLayoutInterface for SimdType {
    fn data_layout(&self, ctx: &Context, cx: LayoutCx<'_>) -> Result<Layout, LayoutError> {
        let ty = self.get_self_handle(ctx);
        let lane = match self.dtype {
            SimdDtypeSlot::Address => cx.pointer(),
            _ => lane_layout(known_dtype(ctx, self).ok_or_else(|| symbolic(ctx, ty))?),
        };
        let width = known_width(ctx, self).ok_or_else(|| symbolic(ctx, ty))?;
        let lanes = u64::try_from(width).map_err(|_| {
            LayoutError::Unsupported(format!("'{}' has a negative SIMD width", source(ctx, ty)))
        })?;
        Ok(Layout::new(lane.size * lanes, lane.align))
    }
}

impl DataLayoutInterface for PointerType {
    fn data_layout(&self, ctx: &Context, cx: LayoutCx<'_>) -> Result<Layout, LayoutError> {
        cx.pointer_in(ctx, self.get_self_handle(ctx), &self.address_space)
    }
}

impl DataLayoutInterface for RefType {
    fn data_layout(&self, ctx: &Context, cx: LayoutCx<'_>) -> Result<Layout, LayoutError> {
        cx.pointer_in(ctx, self.get_self_handle(ctx), &self.address_space)
    }
}

/// One address per element, the `!kgen.struct` of pointers upstream lowers a
/// `!lit.ref.pack` to.
impl DataLayoutInterface for RefPackType {
    fn data_layout(&self, _: &Context, cx: LayoutCx<'_>) -> Result<Layout, LayoutError> {
        Ok(compose(&vec![cx.pointer(); self.elements.len()]).layout)
    }
}

/// A retained callable is the two-word `{ invoke: ptr, env: ptr }` value.
///
/// The environment record it points at is frame-local storage of its creating
/// `mojito.closure_make`, not part of the value.
impl DataLayoutInterface for FuncType {
    fn data_layout(&self, _: &Context, cx: LayoutCx<'_>) -> Result<Layout, LayoutError> {
        Ok(callable(cx))
    }
}

/// A generic function's value is the same callable as a function's, as
/// upstream lays a parametric function type out as its function value. Any
/// other generator is a compile-time value, which holds nothing.
impl DataLayoutInterface for GeneratorType {
    fn data_layout(&self, ctx: &Context, cx: LayoutCx<'_>) -> Result<Layout, LayoutError> {
        Ok(function(ctx, self.get_self_handle(ctx)).map_or(Layout::ZERO, |_| callable(cx)))
    }
}

impl DataLayoutInterface for StructType {
    fn data_layout(&self, ctx: &Context, cx: LayoutCx<'_>) -> Result<Layout, LayoutError> {
        Ok(cx.struct_layout(ctx, &self.0)?.layout)
    }
}

impl DataLayoutInterface for RuntimePackType {
    fn data_layout(&self, ctx: &Context, cx: LayoutCx<'_>) -> Result<Layout, LayoutError> {
        Ok(cx.struct_layout(ctx, &self.0)?.layout)
    }
}

impl DataLayoutInterface for VariantType {
    fn data_layout(&self, ctx: &Context, cx: LayoutCx<'_>) -> Result<Layout, LayoutError> {
        Ok(cx.variant_layout(ctx, &self.0)?.layout)
    }
}

/// `!pop.array<n, T>`: `n` elements, each padded to its alignment.
impl DataLayoutInterface for ArrayType {
    fn data_layout(&self, ctx: &Context, cx: LayoutCx<'_>) -> Result<Layout, LayoutError> {
        let ArraySizeSlot::Known(size) = self.size else {
            return Err(symbolic(ctx, self.get_self_handle(ctx)));
        };
        let element = cx.layout_of(ctx, self.element)?;
        Ok(Layout::new(element.size * size, element.align))
    }
}

/// A declared struct lays out as its fields, but for the forms the compiler
/// itself defines.
impl DataLayoutInterface for lit::StructType {
    fn data_layout(&self, ctx: &Context, cx: LayoutCx<'_>) -> Result<Layout, LayoutError> {
        let ty = self.get_self_handle(ctx);
        // A vector lays out as its `!kgen.simd` storage, the field
        // upstream's `LowerKGENToLLVM` lowers the `SIMD` struct to.
        if let Some(storage) = simd_storage(ctx, ty) {
            return cx.layout_of(ctx, storage);
        }
        // Upstream's `IntLiteral[v]`, `FloatLiteral[v]`, and
        // `StringLiteral[v]` are structs with no fields: the number or text
        // is the type's `value` parameter.
        if literal_slot(ctx, ty).is_some() {
            return Ok(Layout::ZERO);
        }
        // A `Pointer` application lays out as its one declared field, the
        // `!kgen.pointer<T, address_space>` its arguments name, whatever
        // instance the elaboration has discovered.
        if let Some(space) = pointer_struct(ctx, ty).and_then(|pointer| pointer.space(ctx)) {
            return cx.pointer_in(ctx, ty, &space);
        }
        if let Some(fields) = cx.structs.declared_fields(ctx, ty)? {
            return Ok(cx.struct_layout(ctx, &fields)?.layout);
        }
        // A tuple no elaboration declared (`Tuple[]`, a payload-free `union`
        // case) lays out as its elements, as its pack does.
        let elements = tuple_elements(ctx, ty).ok_or_else(|| {
            LayoutError::Unsupported(format!(
                "struct '{}' has no declaration to lay out",
                self.symbol
            ))
        })?;
        Ok(cx.struct_layout(ctx, &elements)?.layout)
    }
}

/// The two pointers a callable's value is.
fn callable(cx: LayoutCx<'_>) -> Layout {
    compose(&[cx.pointer(), cx.pointer()]).layout
}

/// The refusal of the type `ty`, which names a parameter.
fn symbolic(ctx: &Context, ty: TypeHandle) -> LayoutError {
    LayoutError::Symbolic(source(ctx, ty).to_string())
}

/// The refusal of the type `ty`, which has no native representation.
fn no_layout(ctx: &Context, ty: TypeHandle) -> LayoutError {
    LayoutError::Unsupported(format!(
        "type has no native layout yet: {}",
        source(ctx, ty)
    ))
}

register_type_interfaces! {
    DataLayoutInterface => [
        IndexType,
        IntegerType,
        DTypeType,
        NoneType,
        StringType,
        SimdType,
        PointerType,
        RefType,
        RefPackType,
        FuncType,
        GeneratorType,
        StructType,
        RuntimePackType,
        VariantType,
        ArrayType,
        lit::StructType,
    ],
}

#[cfg(test)]
mod tests;
