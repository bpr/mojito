//! Upstream's interpreter dialect (`InterpreterAttrs.td`): the attributes
//! the compile-time interpreter's memory model names.
//!
//! [`UninitMemAttr`] is `#interp.uninitmem`, the value of a promoted slot no
//! store reached, which a `kgen.param_constant` materializes
//! ([`crate::kgen::constant::Constant::uninit_mem`]).
//! [`StoreToMemAttr`] is `#interp.store_to_mem`, a value a compile-time call is
//! passed by reference.

use std::fmt;

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, format, pliron_attr,
};
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use crate::bytecode::{bytecode, expressions};
use crate::display::{Held, PrinterContext, print_call, write_list, write_parameter};
use crate::kgen::attr_interfaces::{
    OperationAttr, ParameterAttr, SubElementReplacer, replace_type,
};
use crate::kgen::param::aggregate::verify_constants;
use crate::kgen::param::error::ParamError;
use crate::kgen::param::order::{
    OPERATION_RANK, Term, form, held_term, list, number, operation, optional,
};
use crate::kgen::param::param_op::OperationPlace;
use crate::kgen::param::unary::verify_result;
use crate::kgen::param::{ParamKey, generator};
use crate::kgen::types::PointerType;
use crate::lit::types::RefType;
use crate::pop::memory::address_element;
use crate::registration::register_attr_interfaces;
use crate::types::isa;

/// `#interp.uninitmem : T`: uninitialized memory of type `T`.
///
/// It may be loaded and stored but never turned into a concrete value. Its type is
/// its one parameter, as upstream's `AttributeSelfTypeParameter` is.
#[pliron_attr(name = "interp.uninitmem", format = "`<` $ty `>`", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct UninitMemAttr {
    pub ty: TypeHandle,
}

impl TypedAttrInterface for UninitMemAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

impl ParameterAttr for UninitMemAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { ty })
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
        vec![form(26, [])]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        _: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        f.write_str("_REMOVED_ARG")
    }
}

/// `#interp.store_to_mem`: a reference to `value` stored in compile-time memory,
/// which a compile-time call passes at a `ref` parameter, as upstream's `apply`
/// does (`apply(f, store_to_mem(v))`).
///
/// Over a constant it is a constant itself, the frozen reference.
#[pliron_attr(name = "interp.store_to_mem", format = "`<` $value `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct StoreToMemAttr {
    pub value: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for StoreToMemAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let holds = isa::<RefType>(ctx, self.ty) || isa::<PointerType>(ctx, self.ty);
        verify_result(ctx, "interp.store_to_mem", self.ty, "a reference's", holds)
    }
}

impl TypedAttrInterface for StoreToMemAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

impl ParameterAttr for StoreToMemAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { ty, ..self.clone() })
    }

    /// The value of a reference that is no constant.
    fn operands(&self, ctx: &Context) -> Vec<ParamKey> {
        if self.is_constant(ctx) {
            Vec::new()
        } else {
            vec![self.value]
        }
    }

    fn is_constant(&self, ctx: &Context) -> bool {
        self.value.is_constant(ctx)
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        generator::is_closed(ctx, self.value)
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let (value, ty) = (walk.param(self.value)?, walk.declared(self.ty)?);
        if (value, ty) == (self.value, self.ty) {
            return Ok(key);
        }
        if self.is_constant(ctx) {
            return Ok(ParamKey::new(ctx, Self { value, ty }));
        }
        Self::get(ctx, value)
    }

    fn rank(&self, ctx: &Context) -> u8 {
        if self.is_constant(ctx) {
            0
        } else {
            OPERATION_RANK
        }
    }

    fn terms(&self, ctx: &Context) -> Vec<Term> {
        if self.is_constant(ctx) {
            return vec![form(15, [held_term(ctx, self.value)])];
        }
        operation(OperationPlace::StoreToMem as u8, &[self.value])
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        parent: u8,
    ) -> fmt::Result {
        // A reference shows as its referent, as the pin spells the call that
        // passes it (`bc(String("ab"))`).
        if self.is_constant(printer.ctx) {
            return write!(f, "{}", printer.source(Held(self.value)));
        }
        print_call(f, parent, |f| {
            write_parameter(f, printer, self.value, parent)
        })
    }
}

impl OperationAttr for StoreToMemAttr {
    fn place(&self) -> u8 {
        OperationPlace::StoreToMem as u8
    }

    fn is_typed_apart(&self) -> bool {
        false
    }

    fn fold_over(
        &self,
        ctx: &Context,
        operands: &[ParamKey],
        _: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        match operands {
            [value] => Self::get(ctx, *value),
            _ => Err(ParamError::Arity {
                operation: "store_to_mem".to_string(),
                found: operands.len(),
            }),
        }
    }
}

/// `#interp.pointer`: a pointer by its address, as the null one is, which
/// addresses no memory the compiler knows.
#[pliron_attr(name = "interp.pointer", format = "`<` $addr `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct PointerAttr {
    pub addr: i64,
    pub ty: TypeHandle,
}

impl Verify for PointerAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let holds = address_element(ctx, self.ty).is_some();
        verify_result(ctx, "interp.pointer", self.ty, "a pointer's", holds)
    }
}

impl TypedAttrInterface for PointerAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

impl ParameterAttr for PointerAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { ty, ..self.clone() })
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
        vec![form(14, [optional(None), number(self.addr)])]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        _: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        write!(f, "ptr({}, dangling)", self.addr)
    }
}

/// `#interp.memref`: a pointer into frozen compile-time memory, `offset` elements
/// past the first of `cells`.
///
/// Upstream's memory is a model of blobs of bytes, each pointer among them an
/// index of a blob and an offset. Mojito's is the typed value of each slot.
#[pliron_attr(
    name = "interp.memref",
    format = "`<[` vec($cells, CharSpace(`,`)) `], ` $offset `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct MemRefAttr {
    pub cells: Vec<PayloadCell>,
    pub offset: i64,
    pub ty: TypeHandle,
}

impl MemRefAttr {
    /// The value of each slot that holds one, in order.
    pub fn written(&self) -> impl Iterator<Item = ParamKey> {
        self.cells.iter().filter_map(PayloadCell::written)
    }

    /// The same memory with the value of each written slot replaced by what
    /// `replace` answers.
    ///
    /// # Errors
    ///
    /// The first error `replace` raises.
    pub fn try_map<E>(
        &self,
        mut replace: impl FnMut(ParamKey) -> std::result::Result<ParamKey, E>,
    ) -> std::result::Result<Vec<PayloadCell>, E> {
        let cell = |cell: &PayloadCell| match cell {
            PayloadCell::Written(value) => replace(*value).map(PayloadCell::Written),
            PayloadCell::Empty => Ok(PayloadCell::Empty),
        };
        self.cells.iter().map(cell).collect()
    }
}

impl Verify for MemRefAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_constants(ctx, "interp.memref", &self.written().collect::<Vec<_>>())?;
        let holds = address_element(ctx, self.ty).is_some();
        verify_result(ctx, "interp.memref", self.ty, "a pointer's", holds)
    }
}

impl TypedAttrInterface for MemRefAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

impl ParameterAttr for MemRefAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { ty, ..self.clone() })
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
        let cells = self.try_map(|value| walk.param(value))?;
        let ty = walk.declared(self.ty)?;
        if cells == self.cells && ty == self.ty {
            return Ok(key);
        }
        let offset = self.offset;
        Ok(ParamKey::new(ctx, Self { cells, offset, ty }))
    }

    fn rank(&self, _: &Context) -> u8 {
        0
    }

    fn terms(&self, ctx: &Context) -> Vec<Term> {
        let cells = list(&self.cells, |cell| {
            optional(cell.written().map(|value| held_term(ctx, value)))
        });
        vec![form(14, [optional(Some(cells)), number(self.offset)])]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        write!(f, "ptr({}, [", self.offset)?;
        write_list(f, self.cells.iter().map(|cell| printer.source(cell)))?;
        f.write_str("])")
    }
}

/// One slot of frozen memory: written, or never written or moved out.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadCell {
    Written(ParamKey),
    Empty,
}

impl PayloadCell {
    /// The value the slot holds.
    pub const fn written(&self) -> Option<ParamKey> {
        match self {
            Self::Written(value) => Some(*value),
            Self::Empty => None,
        }
    }
}

/// Whether the constant `key` is frozen memory, a pointer or a stored reference, or
/// a removed argument.
pub fn is_memory(ctx: &Context, key: ParamKey) -> bool {
    key.isa::<MemRefAttr>(ctx)
        || key.isa::<PointerAttr>(ctx)
        || key.isa::<UninitMemAttr>(ctx)
        || key.as_stored(ctx).is_some()
}

expressions! {
    0x80 StoreToMemAttr { value, ty },
    0x81 UninitMemAttr { ty },
    0x82 PointerAttr { addr, ty },
    0x83 MemRefAttr { cells, offset, ty },
}

bytecode! {
    enum PayloadCell { 0 Written(value), 1 Empty }
}

register_attr_interfaces! {
    TypedAttrInterface => [UninitMemAttr, StoreToMemAttr, PointerAttr, MemRefAttr],
    ParameterAttr => [UninitMemAttr, StoreToMemAttr, PointerAttr, MemRefAttr],
    OperationAttr => [StoreToMemAttr],
}
