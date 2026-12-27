//! Upstream POP's memory ops (`POPOps.td`).
//!
//! They are `pop.stack_allocation`, its lifetime markers
//! `pop.stack_alloc.lifetime.start` and `.end`, `pop.load`, `pop.store`,
//! `pop.array.gep`, `pop.pointer.bitcast`, and `pop.global_constant`,
//! spelled
//! `pop.stack_alloc_lifetime_start`, `pop.stack_alloc_lifetime_end`,
//! `pop.array_gep`, and `pop.pointer_bitcast` as Pliron's op names are
//! identifiers.
//!
//! Each declares its effects ([`MemoryEffectsInterface`]), and a lifetime marker's fall on each
//! allocation it names, so one naming none has none. A `pop.load` or
//! `pop.store` carrying an `ordering` is an atomic load or store
//! ([`crate::pop::atomic`]), which reads and writes. An address is upstream's `!kgen.pointer`;
//! as gaps, a load or store also reads through a `!lit.ref` or a `Pointer`
//! ([`address_element`]), and a bitcast also retypes a `Pointer`, where
//! upstream reaches the `!kgen.pointer` a `Pointer` wraps first
//! (`docs/notes/hlcf-dialect.md` §Memory).

use pliron::builtin::attributes::{IntegerAttr, UnitAttr};
use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface, OneResultInterface,
};
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{op_interface_impl, pliron_op};
use pliron::linked_list::LinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::utils::apint::APInt;
use pliron::value::Value;
use pliron::verify_err;

use mojito_ast::lang_items::LangItem;
use mojito_types::mlir::AtomicOp;

use mojito_types::types::{Ty, storage_ty};

use super::atomic::{is_atomic_access, verify_access_ordering};
use super::types::ArrayType;
use crate::effects::{Effects, MemoryEffectsInterface, side_effects};
use crate::fold::rules::recursively_empty;
use crate::fold::{Canonicalize, FoldAdaptor, defined_by};
use crate::hlcf::ops::new_op;
use crate::kgen::conformance::ATTR_KEY_VALUE;
use crate::kgen::constant::{
    Constant, ConstantAttr, ParamConstantOp, constant_of, import_constant, replace_constant,
    set_constant,
};
use crate::kgen::param::boolean::{as_bool, reads_binder, truth};
use crate::kgen::param::domain::is_struct;
use crate::kgen::param::order::same_type;
use crate::kgen::types::PointerType;
use crate::lit::application::address_space_slot;
use crate::lit::origin::{
    OriginKey, TypedOrigin, holds_loan, is_symbolic_cast, pointer_parts, reference_mutability,
};
use crate::lit::types::{OriginMutSlot, OriginType, RefType, StructType};
use crate::mojito::constant::ATTR_KEY_MOJITO_CONST_FORM;
use crate::type_facts::{accessible_as, atomic_holds};
use crate::types::{PayloadAddressSpace, PayloadTyArg, dyn_cast, import_type, isa};
use crate::value::Const;

pliron::dict_key!(
    /// The key of a `pop.stack_allocation`'s element count.
    ATTR_KEY_COUNT,
    "count"
);
pliron::dict_key!(
    /// The key of a `pop.stack_allocation`'s `markedLifetimes` unit.
    ATTR_KEY_MARKED_LIFETIMES,
    "markedLifetimes"
);

/// `pop.stack_allocation`: fresh stack storage for `count` values of its
/// result's element type, as `LowerLIT` makes of a `lit.var.decl`: one
/// value, its lifetimes marked. A named variable's allocation is located
/// at a `NameLoc` of its name around its span's location, where upstream
/// names the variable in a debug-info declaration.
#[pliron_op(
    name = "pop.stack_allocation",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<0>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct StackAllocationOp;

impl StackAllocationOp {
    /// One value's storage, addressed by a `result`, its lifetimes
    /// marked.
    pub fn new(ctx: &mut Context, result: TypeHandle) -> Self {
        let op: Self = new_op(ctx, vec![result], Vec::new(), 0);
        let count = index_attr(ctx, 1);
        let attributes = &mut op.get_operation().deref_mut(ctx).attributes;
        attributes.set(ATTR_KEY_COUNT.clone(), count);
        attributes.set(ATTR_KEY_MARKED_LIFETIMES.clone(), UnitAttr::new());
        op
    }

    /// How many values the storage holds.
    pub fn count(&self, ctx: &Context) -> Option<u64> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<IntegerAttr>(&ATTR_KEY_COUNT)
            .map(|count| count.value().to_u64())
    }

    /// Whether lifetime markers may name the storage.
    pub fn marked(&self, ctx: &Context) -> bool {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<UnitAttr>(&ATTR_KEY_MARKED_LIFETIMES)
            .is_some()
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for StackAllocationOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::ALLOCATES
    }
}

#[op_interface_impl]
impl SideEffects for StackAllocationOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

impl Verify for StackAllocationOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        match self.count(ctx) {
            Some(1) => {}
            Some(count) => {
                return verify_err!(
                    self.loc(ctx),
                    "`pop.stack_allocation` allocates one value, not {count}"
                );
            }
            None => {
                return verify_err!(self.loc(ctx), "`pop.stack_allocation` carries its `count`");
            }
        }
        let result = self.result_type(ctx);
        if !isa::<PointerType>(ctx, result) {
            return verify_err!(
                self.loc(ctx),
                "`pop.stack_allocation` yields a `!kgen.pointer`, not {}",
                result.disp(ctx)
            );
        }
        Ok(())
    }
}

/// `pop.stack_alloc.lifetime.start`: the start of a value's lifetime in
/// each allocation its operands address, as `LowerLIT` makes of a
/// `lit.var.lifetime.start`.
#[pliron_op(
    name = "pop.stack_alloc_lifetime_start",
    format,
    interfaces = [NRegionsInterface<0>, NResultsInterface<0>]
)]
pub struct StackAllocLifetimeStartOp;

impl StackAllocLifetimeStartOp {
    /// The start of a lifetime in each of `values`.
    pub fn new(ctx: &mut Context, values: Vec<Value>) -> Self {
        new_op(ctx, Vec::new(), values, 0)
    }
}

/// The marker allocates each operand, and does nothing when it names none.
#[op_interface_impl]
impl MemoryEffectsInterface for StackAllocLifetimeStartOp {
    fn effects(&self, ctx: &Context) -> Effects {
        marker_effects(ctx, self.get_operation(), Effects::ALLOCATES)
    }
}

/// Its effect falls on each operand, and MLIR's `wouldOpBeTriviallyDead`
/// never discounts an `Allocate` or `Free` of an operand: a marker naming
/// none has no effect, and is dead.
#[op_interface_impl]
impl SideEffects for StackAllocLifetimeStartOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        !self.effects(ctx).free_of_effects()
    }
}

/// M1–M3 ([`verify_lifetime_marker`]).
impl Verify for StackAllocLifetimeStartOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_lifetime_marker(self, ctx, "pop.stack_alloc.lifetime.start")
    }
}

/// `pop.stack_alloc.lifetime.end`: the end of the value's lifetime in
/// each allocation its operands address, as `LowerLIT` makes of a
/// `lit.var.lifetime.end`.
#[pliron_op(
    name = "pop.stack_alloc_lifetime_end",
    format,
    interfaces = [NRegionsInterface<0>, NResultsInterface<0>]
)]
pub struct StackAllocLifetimeEndOp;

impl StackAllocLifetimeEndOp {
    /// The end of the lifetime in each of `values`.
    pub fn new(ctx: &mut Context, values: Vec<Value>) -> Self {
        new_op(ctx, Vec::new(), values, 0)
    }
}

/// The marker frees each operand, and does nothing when it names none.
#[op_interface_impl]
impl MemoryEffectsInterface for StackAllocLifetimeEndOp {
    fn effects(&self, ctx: &Context) -> Effects {
        marker_effects(ctx, self.get_operation(), Effects::FREES)
    }
}

/// As [`StackAllocLifetimeStartOp`]'s.
#[op_interface_impl]
impl SideEffects for StackAllocLifetimeEndOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        !self.effects(ctx).free_of_effects()
    }
}

/// M1–M3 ([`verify_lifetime_marker`]).
impl Verify for StackAllocLifetimeEndOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_lifetime_marker(self, ctx, "pop.stack_alloc.lifetime.end")
    }
}

/// `pop.load`: the value its address operand addresses, typed as the
/// address's element.
#[pliron_op(
    name = "pop.load",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct LoadOp;

impl LoadOp {
    /// The load through `address` of a `result`.
    pub fn new(ctx: &mut Context, address: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![address], 0)
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for LoadOp {
    fn effects(&self, ctx: &Context) -> Effects {
        access_effects(ctx, self.get_operation(), Effects::READS)
    }
}

/// An atomic load also writes.
#[op_interface_impl]
impl SideEffects for LoadOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// `LoadOp::canonicalize`: a load right after a store through its pointer is
/// the value stored, which the load reads back whatever its type owns.
impl Canonicalize for LoadOp {
    fn canonicalize(&self, ctx: &mut Context, _adaptor: &FoldAdaptor<'_>) -> Result<bool> {
        let op = self.get_operation();
        let before = op.deref(ctx).get_prev();
        let Some(store) = before.filter(|before| Operation::is_op::<StoreOp>(*before, ctx)) else {
            return Ok(false);
        };
        let (value, stored) = {
            let store = store.deref(ctx);
            (store.get_operand(0), store.get_operand(1))
        };
        let loaded = self.get_result(ctx);
        let forwards = stored == self.get_operand(ctx)
            && !is_atomic_access(ctx, op)
            && !is_atomic_access(ctx, store)
            && same_type(ctx, loaded.get_type(ctx), value.get_type(ctx));
        if forwards {
            loaded.replace_all_uses_with(ctx, &value);
            Operation::erase(op, ctx);
        }
        Ok(forwards)
    }
}

/// Its result is its address's element, and an atomic load's ordering
/// is one a load takes (AL1).
impl Verify for LoadOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let address = self.get_operand(ctx).get_type(ctx);
        let result = self.result_type(ctx);
        verify_accessed(self, ctx, address, result, "result")?;
        verify_access_ordering(self, ctx, AtomicOp::Load)
    }
}

/// `pop.store`: store operand 0 where the address operand 1 addresses,
/// typed as the address's element.
#[pliron_op(
    name = "pop.store",
    format,
    interfaces = [NRegionsInterface<0>, NOpdsInterface<2>, NResultsInterface<0>]
)]
pub struct StoreOp;

impl StoreOp {
    /// The store of `value` through `address`.
    pub fn new(ctx: &mut Context, value: Value, address: Value) -> Self {
        new_op(ctx, Vec::new(), vec![value, address], 0)
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for StoreOp {
    fn effects(&self, ctx: &Context) -> Effects {
        access_effects(ctx, self.get_operation(), Effects::WRITES)
    }
}

#[op_interface_impl]
impl SideEffects for StoreOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// `StoreOp::canonicalize`: a store of a value that occupies no bytes, or of
/// `#interp.uninitmem`, which the memory may be assumed to hold, goes.
impl Canonicalize for StoreOp {
    fn canonicalize(&self, ctx: &mut Context, adaptor: &FoldAdaptor<'_>) -> Result<bool> {
        let op = self.get_operation();
        if is_atomic_access(ctx, op) {
            return Ok(false);
        }
        let value = op.deref(ctx).get_operand(0);
        let uninitialized = defined_by::<ParamConstantOp>(ctx, value)
            .and_then(|constant| constant.constant(ctx))
            .is_some_and(|constant| matches!(constant.value, ConstantAttr::UninitMem(_)));
        let writes_nothing =
            uninitialized || recursively_empty(ctx, value.get_type(ctx), adaptor.type_decl_info());
        if writes_nothing {
            Operation::erase(op, ctx);
        }
        Ok(writes_nothing)
    }
}

/// Its value is its address's element, and an atomic store's ordering is
/// one a store takes (AS1).
impl Verify for StoreOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation().deref(ctx);
        let value = op.get_operand(0).get_type(ctx);
        let address = op.get_operand(1).get_type(ctx);
        drop(op);
        verify_accessed(self, ctx, address, value, "value")?;
        verify_access_ordering(self, ctx, AtomicOp::Store)
    }
}

/// `pop.array.gep`: the `!kgen.pointer` to element `index`, operand 1, of
/// the `!pop.array` operand 0 addresses. It reads nothing and checks no
/// bound.
#[pliron_op(
    name = "pop.array_gep",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<2>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct ArrayGepOp;

impl ArrayGepOp {
    /// The address of element `index` of the array `array` addresses,
    /// typed `result`.
    pub fn new(ctx: &mut Context, array: Value, index: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![array, index], 0)
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for ArrayGepOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::MAY_TRAP
    }
}

#[op_interface_impl]
impl SideEffects for ArrayGepOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

impl Verify for ArrayGepOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation().deref(ctx);
        let array = op.get_operand(0).get_type(ctx);
        let index = op.get_operand(1).get_type(ctx);
        drop(op);
        let Some(element) = dyn_cast::<PointerType>(ctx, array)
            .and_then(|pointer| dyn_cast::<ArrayType>(ctx, pointer.element))
            .map(|array| array.element)
        else {
            return verify_err!(
                self.loc(ctx),
                "`pop.array_gep` indexes a `!kgen.pointer` to a `!pop.array`, not {}",
                array.disp(ctx)
            );
        };
        let expected = import_type(ctx, &storage_ty(&Ty::int()))?;
        if index != expected {
            return verify_err!(
                self.loc(ctx),
                "`pop.array_gep`'s index is a {}, not {}",
                expected.disp(ctx),
                index.disp(ctx)
            );
        }
        let result = self.result_type(ctx);
        if dyn_cast::<PointerType>(ctx, result)
            .is_none_or(|pointer| !accessible_as(ctx, pointer.element, element))
        {
            return verify_err!(
                self.loc(ctx),
                "`pop.array_gep` yields a `!kgen.pointer` to its element {}, not {}",
                element.disp(ctx),
                result.disp(ctx)
            );
        }
        Ok(())
    }
}

/// `pop.pointer.bitcast`: its operand's address retyped to its result's
/// pointee, between two `!kgen.pointer`s or, as a gap, two `Pointer`s
/// whose origin keeps its mutability.
#[pliron_op(
    name = "pop.pointer_bitcast",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct PointerBitcastOp;

impl PointerBitcastOp {
    /// `input` retyped to `output`.
    pub fn new(ctx: &mut Context, input: Value, output: TypeHandle) -> Self {
        new_op(ctx, vec![output], vec![input], 0)
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for PointerBitcastOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::PURE
    }
}

#[op_interface_impl]
impl SideEffects for PointerBitcastOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

impl Verify for PointerBitcastOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let input = self.get_operand(ctx).get_type(ctx);
        let output = self.result_type(ctx);
        if isa::<PointerType>(ctx, input) && isa::<PointerType>(ctx, output) {
            return Ok(());
        }
        let (Some(from), Some(to)) = (pointer_struct(ctx, input), pointer_struct(ctx, output))
        else {
            return verify_err!(
                self.loc(ctx),
                "`pop.pointer_bitcast` retypes a `!kgen.pointer` or a `Pointer` to its own kind, not {} to {}",
                input.disp(ctx),
                output.disp(ctx)
            );
        };
        if from.mutability != to.mutability {
            return verify_err!(
                self.loc(ctx),
                "`pop.pointer_bitcast` from {} to {} changes the origin's mutability",
                input.disp(ctx),
                output.disp(ctx)
            );
        }
        Ok(())
    }
}

/// `pop.global_constant`: the `!kgen.pointer` to a read-only, program-wide
/// copy of its typed `value`, which is the result's element, as upstream's
/// `PointerElementType<"result", "value">` requires. Its `value` is a constant
/// op's ([`Constant`]), the `mojito.const_form` gap included. Mojito keeps no
/// `alignment`, upstream's optional attribute.
#[pliron_op(
    name = "pop.global_constant",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<0>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct GlobalConstantOp;

impl GlobalConstantOp {
    /// The address of `constant`, typed `result`.
    pub fn new(ctx: &mut Context, constant: Constant, result: TypeHandle) -> Self {
        let op: Self = new_op(ctx, vec![result], Vec::new(), 0);
        set_constant(
            ctx,
            op.get_operation(),
            &ATTR_KEY_VALUE,
            &ATTR_KEY_MOJITO_CONST_FORM,
            constant,
        );
        op
    }

    /// The value and its form gap; `None` without a value.
    pub fn constant(&self, ctx: &Context) -> Option<Constant> {
        constant_of(
            ctx,
            self.get_operation(),
            &ATTR_KEY_VALUE,
            &ATTR_KEY_MOJITO_CONST_FORM,
        )
    }

    /// The value attribute standing for `value` on a `pop.global_constant`
    /// yielding `result`: typed as the element its result addresses.
    pub fn import_value(ctx: &Context, value: &Const, result: TypeHandle) -> Result<Constant> {
        import_constant(ctx, value, Self::element(ctx, result))
    }

    /// The type of the value a `pop.global_constant` yielding `result` copies.
    pub fn element(ctx: &Context, result: TypeHandle) -> TypeHandle {
        dyn_cast::<PointerType>(ctx, result).map_or(result, |pointer| pointer.element)
    }

    /// Replace the value and its form gap with `constant`, as upstream's
    /// elaborator sets a concretized attribute on the op it processes.
    pub fn set_constant(&self, ctx: &Context, constant: Constant) {
        replace_constant(
            ctx,
            self.get_operation(),
            &ATTR_KEY_VALUE,
            &ATTR_KEY_MOJITO_CONST_FORM,
            constant,
        );
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for GlobalConstantOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::PURE
    }
}

/// Upstream's op is `Pure`.
#[op_interface_impl]
impl SideEffects for GlobalConstantOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// C1 to C3.
impl Verify for GlobalConstantOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(constant) = self.constant(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`pop.global_constant` requires a `kgen.param_expr` or `interp.uninitmem` value"
            );
        };
        let result = self.result_type(ctx);
        let Some(pointer) = dyn_cast::<PointerType>(ctx, result) else {
            return verify_err!(
                self.loc(ctx),
                "`pop.global_constant` yields a `!kgen.pointer`, not {}",
                result.disp(ctx)
            );
        };
        let value = constant.value.ty(ctx);
        if value != pointer.element {
            return verify_err!(
                self.loc(ctx),
                "`pop.global_constant`'s value is a {}, not the element type {}",
                value.disp(ctx),
                pointer.element.disp(ctx)
            );
        }
        Ok(())
    }
}

/// The element an address of type `ty` addresses: a `!kgen.pointer`'s, a
/// `!lit.ref`'s referent, or a `Pointer`'s pointee.
pub fn address_element(ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
    dyn_cast::<PointerType>(ctx, ty)
        .map(|pointer| pointer.element)
        .or_else(|| dyn_cast::<RefType>(ctx, ty).map(|reference| reference.referent))
        .or_else(|| pointer_struct(ctx, ty).map(|pointer| pointer.element))
}

/// The address space of an address of type `ty` ([`address_element`]).
pub fn address_space(ctx: &Context, ty: TypeHandle) -> Option<PayloadAddressSpace> {
    dyn_cast::<PointerType>(ctx, ty)
        .map(|pointer| pointer.address_space.clone())
        .or_else(|| dyn_cast::<RefType>(ctx, ty).map(|held| held.address_space.clone()))
        .or_else(|| pointer_struct(ctx, ty)?.space(ctx))
}

/// The element and the address space of an address of type `ty`; `None` for a
/// type that is none, a `Pointer` whose `address_space` is no such value among
/// them.
pub fn address_parts(ctx: &Context, ty: TypeHandle) -> Option<(TypeHandle, PayloadAddressSpace)> {
    address_element(ctx, ty).zip(address_space(ctx, ty))
}

/// The element of a `Pointer` application whose address space is known or
/// symbolic, its provenance spelled or erased.
pub fn pointer_layout(ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
    let pointer = pointer_struct(ctx, ty)?;
    pointer.space(ctx).map(|_| pointer.element)
}

/// A `Pointer[mut, T, origin, address_space]`'s arguments.
pub struct PointerStruct {
    pub mutability: PayloadTyArg,
    pub element: TypeHandle,
    pub origin: OriginKey,
    pub address_space: PayloadTyArg,
}

impl PointerStruct {
    /// The parts of a `Pointer` applied to `args`, its provenance spelled or
    /// erased, as `TyKind::pointer_layout` reads them.
    pub fn of_arguments(args: &[PayloadTyArg]) -> Option<Self> {
        let [
            mutability,
            PayloadTyArg::Ty(element),
            PayloadTyArg::Origin { origin, .. },
            address_space,
        ] = args
        else {
            return None;
        };
        Some(Self {
            mutability: mutability.clone(),
            element: *element,
            origin: *origin,
            address_space: address_space.clone(),
        })
    }

    /// The address space the `address_space` argument is.
    pub fn space(&self, ctx: &Context) -> Option<PayloadAddressSpace> {
        match &self.address_space {
            PayloadTyArg::Val(space) => address_space_slot(ctx, *space).ok(),
            _ => None,
        }
    }

    /// The `!lit.ref` the pointer holds: its element, at the origin and the
    /// mutability its canonical form spells ([`pointer_parts`]).
    ///
    /// `None` for an erased argument, for a `mut` that is neither known nor a
    /// binder's read, for a binder's over a symbolic cast, whose own mutability
    /// the application keeps until it folds, and for an origin no pointer holds.
    pub fn reference(&self, ctx: &Context) -> Option<RefType> {
        let (PayloadTyArg::Val(mutability), PayloadTyArg::Val(space)) =
            (&self.mutability, &self.address_space)
        else {
            return None;
        };
        let mutability = reference_mutability(ctx, *mutability)?;
        if mutability.known().is_none() && is_symbolic_cast(ctx, self.origin) {
            return None;
        }
        let (origin, mutability) = pointer_parts(ctx, self.origin, mutability)?;
        Some(RefType {
            referent: self.element,
            origin: TypedOrigin {
                origin,
                ty: OriginType::get(ctx, mutability).into(),
            },
            address_space: address_space_slot(ctx, *space).ok()?,
        })
    }

    /// The permission of the reference the pointer lends on the storage its
    /// origin names, its `mut` argument: a `Bool`, or the read of the binder
    /// deciding it.
    ///
    /// `None` where the origin holds no loan ([`holds_loan`]), and for an
    /// erased argument, which decodes to no reference.
    pub fn lent_mutability(&self, ctx: &Context) -> Option<OriginMutSlot> {
        let (PayloadTyArg::Val(mutability), PayloadTyArg::Val(space)) =
            (&self.mutability, &self.address_space)
        else {
            return None;
        };
        if !is_struct(ctx, space.get(ctx).ty, LangItem::AddressSpace)
            || !holds_loan(ctx, self.origin)
        {
            return None;
        }
        let decided = as_bool(ctx, *mutability);
        if let Some(mutable) = truth(ctx, decided) {
            return Some(OriginMutSlot::Known(mutable));
        }
        (reads_binder(ctx, decided) && !is_symbolic_cast(ctx, self.origin))
            .then_some(OriginMutSlot::Expr(decided))
    }
}

/// The parts of `ty` when it is a `Pointer` application
/// ([`PointerStruct::of_arguments`]).
pub fn pointer_struct(ctx: &Context, ty: TypeHandle) -> Option<PointerStruct> {
    let pointer = dyn_cast::<StructType>(ctx, ty)?;
    (pointer.symbol == LangItem::Pointer.linked())
        .then(|| PointerStruct::of_arguments(&pointer.args))
        .flatten()
}

/// Whether `ty` is a `Pointer` application whose arguments decode to the
/// reference it holds ([`PointerStruct::reference`]).
pub fn holds_reference(ctx: &Context, ty: TypeHandle) -> bool {
    pointer_struct(ctx, ty).is_some_and(|pointer| pointer.reference(ctx).is_some())
}

/// `value` as upstream's `index`-typed integer attribute, 64 bits wide.
pub(crate) fn index_attr(ctx: &Context, value: u64) -> IntegerAttr {
    IntegerAttr::new(
        IntegerType::get(ctx, 64, Signedness::Signless),
        APInt::from_u64(value, std::num::NonZero::new(64).expect("64 is no zero")),
    )
}

/// A load's result or a store's value, `accessed`, is typed as the
/// element its `address` addresses.
fn verify_accessed(
    op: &dyn Op,
    ctx: &Context,
    address: TypeHandle,
    accessed: TypeHandle,
    what: &str,
) -> Result<()> {
    let name = crate::hlcf::interfaces::op_name(ctx, op.get_operation());
    let Some(element) = address_element(ctx, address) else {
        return verify_err!(
            op.loc(ctx),
            "`{name}` accesses a `!kgen.pointer`, a `!lit.ref`, or a `Pointer`, not {}",
            address.disp(ctx)
        );
    };
    let held = if is_atomic_access(ctx, op.get_operation()) {
        atomic_holds(ctx, accessed, element)
    } else {
        accessible_as(ctx, accessed, element)
    };
    if !held {
        return verify_err!(
            op.loc(ctx),
            "`{name}`'s {what} is a {}, not the element type {}",
            accessed.disp(ctx),
            element.disp(ctx)
        );
    }
    Ok(())
}

/// What the `pop.load` or `pop.store` `op` may do: `effects`, or read and
/// write when it carries an ordering, as upstream's atomic access does.
fn access_effects(ctx: &Context, op: Ptr<Operation>, effects: Effects) -> Effects {
    if is_atomic_access(ctx, op) {
        Effects::READS.with(Effects::WRITES)
    } else {
        effects
    }
}

/// The effects of the marker `op`: `effects` on each operand, and none when
/// it has none, as upstream's `getEffects` adds one per operand.
fn marker_effects(ctx: &Context, op: Ptr<Operation>, effects: Effects) -> Effects {
    if op.deref(ctx).get_num_operands() == 0 {
        Effects::PURE
    } else {
        effects
    }
}

/// A lifetime marker `op`, spelled `name` upstream, as upstream's
/// `verifyLifetimeMarker` checks it: each operand is the result of a
/// `pop.stack_allocation` (M1) that has `markedLifetimes` (M2), and no
/// operand repeats (M3).
fn verify_lifetime_marker(op: &dyn Op, ctx: &Context, name: &str) -> Result<()> {
    let operands: Vec<Value> = op.get_operation().deref(ctx).operands().collect();
    for (at, value) in operands.iter().enumerate() {
        let Some(allocation) = value
            .defining_op()
            .and_then(|defining| Operation::get_op::<StackAllocationOp>(defining, ctx))
        else {
            return verify_err!(
                op.loc(ctx),
                "`{name}` operand {at} is no `pop.stack_allocation`"
            );
        };
        if !allocation.marked(ctx) {
            return verify_err!(
                op.loc(ctx),
                "`{name}` operand {at} is an allocation without `markedLifetimes`"
            );
        }
        if operands[..at].contains(value) {
            return verify_err!(op.loc(ctx), "`{name}` names operand {at} twice");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
