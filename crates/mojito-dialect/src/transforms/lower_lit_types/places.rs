//! A place's address in `lower-lit`'s type phase: upstream's `LowerLIT` making
//! each `lit.ref.struct.ger` a `kgen.struct.gep` (`LowerLIT.cpp:2196`).
//!
//! The chain of steps from a place's root slot to the reference an access
//! or a destroy reads becomes, from the slot's address, a `kgen.struct_gep`
//! per field or element, a `pop.array_gep` per array element, a
//! `pop.offset` per element at a run-time index (after a `pop.load` of the
//! stored pointer a subscript of a `Pointer` reads through), a
//! `pop.variant_bitcast` per alternative's payload, and a `kgen.rebind`
//! per rebind to another type, the address retyped to each step's
//! container first. A place reached through a reference, or rooted at a
//! reference binding, starts from the address the slot holds (its
//! handle) instead of the slot's own: the caller's storage for a
//! parameter bound by address, else the handle loaded, and, when a
//! reference binding binds a reference made of a prefix of the place, past
//! that prefix.

use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::input_error;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::{Error, Result};
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_types::ct::MLIR_VALUE_FIELD;
use mojito_types::types::{Ty, storage_ty};

use super::Walk;
use crate::export::value_register;
use crate::import::builtin_cast;
use crate::kgen::comptime::RebindOp;
use crate::kgen::constant::ParamConstantOp;
use crate::kgen::memory::{GepIndex, StructGepOp, gep_index};
use crate::kgen::param::ParamAttr;
use crate::kgen::param::domain::{closed_type, spelled_type};
use crate::kgen::param::order::same_type;
use crate::kgen::param::value::PayloadValue;
use crate::kgen::types::{PointerType, VariantType};
use crate::kgen::utils::positional_elements;
use crate::lit::var::{GerElement, LoadConsumeOp, RefLoadOp, RefStoreOp, RefStructGerOp};
use crate::memory_rules::{field_index, index_constant, projections_agree, spreads_open_pack};
use crate::mojito::IndexType;
use crate::mojito::aggregate::FieldGetOp;
use crate::mojito::slot::{
    PayloadProject, RefMakeOp, RefProjectOp, carried_place, is_place_step, referent,
};
use crate::place::Place;
use crate::pop::memory::{ArrayGepOp, LoadOp, StoreOp, address_parts, pointer_layout};
use crate::pop::scalar::OffsetOp;
use crate::pop::types::{ArraySizeSlot, ArrayType};
use crate::pop::variant::VariantBitcastOp;
use crate::type_facts::simd_storage;
use crate::types::{dyn_cast, isa};

impl Walk<'_, '_> {
    /// The address the place `reference` reaches, `place` as the emitter names
    /// it, a `!kgen.pointer`, beside the type of the storage there, with the
    /// ops computing it put before `op`, the access, destroy, or reference
    /// reading it, and named in source order: the root's address or the handle
    /// a slot holds, then each step's lowering.
    pub(super) fn place_address(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        reference: Value,
        place: &Place,
    ) -> Result<(Value, TypeHandle)> {
        let mut steps = Vec::new();
        let mut at = reference;
        let var = loop {
            if let Some(&var) = self.by_value.get(&at) {
                break var;
            }
            let Some(step) = at.defining_op().filter(|step| is_place_step(ctx, *step)) else {
                return input_err!(
                    op.deref(ctx).loc(),
                    "a place is reached from a slot by its steps"
                );
            };
            steps.push(step);
            at = step.deref(ctx).get_operand(0);
        };
        let (mut ty, mut address, projected) = self.place_root(ctx, op, var, place)?;
        for step in steps.into_iter().rev().skip(projected) {
            address = self.pointer_in(ctx, op, address, ty, None)?;
            let result = step.deref(ctx).get_result(0).get_type(ctx);
            let Some(recorded) = referent(ctx, result) else {
                return input_err!(op.deref(ctx).loc(), "a place's step is no reference");
            };
            (address, ty) = self.step_address(ctx, op, step, (address, ty), recorded)?;
        }
        let address = self.pointer_in(ctx, op, address, ty, None)?;
        Ok((address, ty))
    }

    /// Where the steps of `place`, rooted at the slot `root`, start: the
    /// type there, its address, and how many steps it is past already.
    fn place_root(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        root: usize,
        place: &Place,
    ) -> Result<(TypeHandle, Value, usize)> {
        let root_ty = self.slots[root].storage;
        let through = place.through.map_or(root, |through| through as usize);
        let Some(through_slot) = self.slots.get(through) else {
            return input_err!(
                op.deref(ctx).loc(),
                "a place is reached through the slot ${through}, which the body does not keep"
            );
        };
        let through_ty = through_slot.storage;
        let binds_through = through_slot.binds_reference();
        // A reference binding's place, when the binding's own place
        // prefixes this one: its handle already addresses that prefix.
        let recorded = place
            .through
            .map(|through| through as usize)
            .filter(|through| *through != root)
            .and_then(|through| {
                let (recorded, ty) = self.bound.get(&through)?;
                (recorded.root == place.root
                    && recorded.proj.len() <= place.proj.len()
                    && recorded
                        .proj
                        .iter()
                        .zip(&place.proj)
                        .all(|(a, b)| projections_agree(ctx, a, b)))
                .then_some((*ty, recorded.proj.len()))
            });
        if let Some((ty, projected)) = recorded {
            let handle = self.handle(ctx, op, through, ty)?;
            return Ok((ty, handle, projected));
        }
        let binds_root = self.slots[root].binds_reference();
        if place.through.is_none() && !binds_root {
            let address = self.address(ctx, op, root)?;
            return Ok((root_ty, address, 0));
        }
        // A pointer local read through itself designates its pointee.
        let bound = referent(ctx, root_ty).filter(|_| binds_root);
        let pointee = || {
            let through_itself =
                place.through == Some(place.root) && !self.binds_caller_storage(root);
            pointer_layout(ctx, root_ty).filter(|_| through_itself)
        };
        let designated = bound.or_else(pointee).unwrap_or(root_ty);
        if self.binds_caller_storage(through) {
            let address = self.address(ctx, op, through)?;
            return Ok((designated, address, 0));
        }
        if pointer_layout(ctx, through_ty).is_some() || binds_through {
            let handle = self.handle(ctx, op, through, designated)?;
            return Ok((designated, handle, 0));
        }
        Err(refusal(
            ctx,
            op,
            &format!(
                " through the non-reference handle `{}`",
                spelled_type(ctx, through_ty)
            ),
        ))
    }

    /// The address `var`'s storage holds, a reference binding's or a
    /// pointer's, as a `!kgen.pointer` to `designated`: a `pop.load` of
    /// it.
    fn handle(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        var: usize,
        designated: TypeHandle,
    ) -> Result<Value> {
        let storage = self.slots[var].storage_ty(ctx);
        let address = self.address(ctx, op, var)?;
        let load = LoadOp::new(ctx, address, storage).get_operation();
        let handle = self.define(ctx, op, load);
        self.pointer_in(ctx, op, handle, designated, None)
    }

    /// The address and type `step` reaches from `address`, a
    /// `!kgen.pointer` to `ty`, the step recording `recorded`.
    fn step_address(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        step: Ptr<Operation>,
        (address, ty): (Value, TypeHandle),
        recorded: TypeHandle,
    ) -> Result<(Value, TypeHandle)> {
        if let Some(ger) = Operation::get_op::<RefStructGerOp>(step, ctx) {
            return match ger.element(ctx) {
                Some(GerElement::Field(field)) => {
                    let info = self.types.type_decl_info();
                    let (index, field_ty) = field_index(ctx, info, ty, &field)
                        .map_err(|what| refusal(ctx, op, &what))?;
                    let index = GepIndex::Known(index as u64);
                    let address = self.struct_gep(ctx, op, address, index, field_ty);
                    // An instance erasing an argument declares a pointer
                    // field's pointee as `None`; the place records the
                    // pointee a subscript through the field strides by.
                    let ty = if pointer_layout(ctx, field_ty).is_some()
                        && pointer_layout(ctx, recorded).is_some()
                    {
                        recorded
                    } else {
                        field_ty
                    };
                    Ok((address, ty))
                }
                Some(GerElement::Index(GepIndex::Known(index))) => {
                    let index = usize::try_from(index).unwrap_or(usize::MAX);
                    self.element_address(ctx, op, address, ty, index)
                }
                Some(GerElement::Index(GepIndex::Expr(attr))) => {
                    let index = GepIndex::of(ctx, &attr);
                    let address = self.struct_gep(ctx, op, address, index, recorded);
                    Ok((address, recorded))
                }
                None => input_err!(
                    op.deref(ctx).loc(),
                    "a `lit.ref_struct_ger` names its element"
                ),
            };
        }
        let project =
            Operation::get_op::<RefProjectOp>(step, ctx).and_then(|project| project.step(ctx));
        match project {
            Some(PayloadProject::Index) => {
                let index = step.deref(ctx).get_operand(1);
                self.index_address(ctx, op, (address, ty), index, recorded)
            }
            Some(PayloadProject::Variant) => {
                let Some(alternatives) =
                    dyn_cast::<VariantType>(ctx, ty).map(|held| held.0.clone())
                else {
                    let ty = spelled_type(ctx, ty);
                    return Err(refusal(
                        ctx,
                        op,
                        &format!(" of a Variant payload of `{ty}`"),
                    ));
                };
                let Some(index) = gep_index(ctx, step) else {
                    return input_err!(op.deref(ctx).loc(), "a Variant step names its alternative");
                };
                // A symbolic alternative's payload is the type the place
                // records, which the elaborator closes with the index.
                let selected = match index {
                    GepIndex::Known(tag) => usize::try_from(tag)
                        .ok()
                        .and_then(|tag| alternatives.get(tag))
                        .copied()
                        .ok_or_else(|| {
                            refusal(
                                ctx,
                                op,
                                &format!(" of the absent Variant alternative {tag}"),
                            )
                        })?,
                    GepIndex::Expr(_) => recorded,
                };
                let pointer = PointerType::generic(ctx, selected);
                let made = VariantBitcastOp::new(ctx, address, index, pointer).get_operation();
                Ok((self.define(ctx, op, made), selected))
            }
            Some(PayloadProject::Rebind) if !same_type(ctx, recorded, ty) => {
                let address = self.rebind_address(ctx, op, address, recorded)?;
                Ok((address, recorded))
            }
            Some(PayloadProject::Rebind) => Ok((address, ty)),
            None => input_err!(
                op.deref(ctx).loc(),
                "a `mojito.ref_project` carries its step"
            ),
        }
    }

    /// The address a subscript by `index` of the tuple, pack, or `Pointer`
    /// of `ty` at `address` reaches, the step recording `recorded`.
    fn index_address(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        (address, ty): (Value, TypeHandle),
        index: Value,
        recorded: TypeHandle,
    ) -> Result<(Value, TypeHandle)> {
        if let Some(elements) = pack_elements(ctx, ty) {
            let open = spreads_open_pack(ctx, &elements);
            match index_attr(ctx, index) {
                Some(attr)
                    if !open
                        && let Some(element) = attr.known()
                        && element < elements.len() =>
                {
                    return self.element_address(ctx, op, address, ty, element);
                }
                // An element at a parameter index, or of a pack whose
                // length is still open, is the type the place records, at
                // the index the elaborator closes, as upstream's
                // `lit.ref.pack.get`.
                Some(attr) if open || matches!(attr, GepIndex::Expr(_)) => {
                    let address = self.struct_gep(ctx, op, address, attr, recorded);
                    return Ok((address, recorded));
                }
                _ if open => {
                    let ty = spelled_type(ctx, ty);
                    return Err(refusal(
                        ctx,
                        op,
                        &format!(" of an element of the open pack `{ty}` by a run-time index"),
                    ));
                }
                _ => {}
            }
            // An empty pack's projection is never reached; it keeps the
            // type the place records.
            let element = elements.first().copied().unwrap_or(recorded);
            if elements
                .iter()
                .any(|other| !same_type(ctx, *other, element))
            {
                return Err(refusal(
                    ctx,
                    op,
                    " of a heterogeneous pack's element by a run-time index",
                ));
            }
            let first = self.pointer_in(ctx, op, address, element, None)?;
            let address = self.offset(ctx, op, first, index)?;
            return Ok((address, element));
        }
        let Some(element) = pointer_layout(ctx, ty) else {
            let ty = spelled_type(ctx, ty);
            return Err(refusal(ctx, op, &format!(" subscripting `{ty}`")));
        };
        let load = LoadOp::new(ctx, address, ty).get_operation();
        let stored = self.define(ctx, op, load);
        let first = self.pointer_in(ctx, op, stored, element, None)?;
        let address = self.offset(ctx, op, first, index)?;
        Ok((address, element))
    }

    /// The address of element `index` of the `!pop.array`, tuple, or pack
    /// of `ty` at `address`, beside the element's type.
    fn element_address(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        address: Value,
        ty: TypeHandle,
        index: usize,
    ) -> Result<(Value, TypeHandle)> {
        let absent = || {
            let ty = spelled_type(ctx, ty);
            refusal(ctx, op, &format!(" of the element {index} of `{ty}`"))
        };
        let array = dyn_cast::<ArrayType>(ctx, ty).map(|array| array.clone());
        if let Some(ArrayType { size, element }) = array {
            let within = |size| u64::try_from(index).is_ok_and(|index| index < size);
            if !matches!(size, ArraySizeSlot::Known(size) if within(size)) {
                return Err(absent());
            }
            let int = closed_type(ctx, &storage_ty(&Ty::int()));
            let k = PayloadValue::Int(i64::try_from(index).unwrap_or(i64::MAX));
            let constant = ParamAttr::constant(ctx, int, k);
            let made = ParamConstantOp::new(ctx, constant.into(), int).get_operation();
            let constant = self.define(ctx, op, made);
            let pointer = PointerType::generic(ctx, element);
            let made = ArrayGepOp::new(ctx, address, constant, pointer).get_operation();
            return Ok((self.define(ctx, op, made), element));
        }
        let Some(elements) = pack_elements(ctx, ty) else {
            let ty = spelled_type(ctx, ty);
            return Err(refusal(ctx, op, &format!(" of an element of `{ty}`")));
        };
        if spreads_open_pack(ctx, &elements) {
            let ty = spelled_type(ctx, ty);
            return Err(refusal(
                ctx,
                op,
                &format!(" of an element of the open pack `{ty}`"),
            ));
        }
        let element = elements.get(index).copied().ok_or_else(absent)?;
        let index = GepIndex::Known(index as u64);
        Ok((self.struct_gep(ctx, op, address, index, element), element))
    }

    /// `kgen.rebind` of the `!kgen.pointer` `address` to a pointer to
    /// `rebound` in its address space, which the elaborator judges per
    /// instance, as upstream's reference `rebind` applies `kgen.rebind` to
    /// the pointer it returns.
    fn rebind_address(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        address: Value,
        rebound: TypeHandle,
    ) -> Result<Value> {
        let ty = address.get_type(ctx);
        let Some((_, space)) = address_parts(ctx, ty) else {
            let ty = spelled_type(ctx, ty);
            return Err(refusal(ctx, op, &format!(" rebinding the address `{ty}`")));
        };
        let pointer = PointerType::get(ctx, rebound, space).into();
        let made = RebindOp::new(ctx, address, pointer).get_operation();
        Ok(self.define(ctx, op, made))
    }

    /// `kgen.struct_gep` at `index`, of type `field`, of the struct
    /// `container` addresses.
    fn struct_gep(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        container: Value,
        index: GepIndex,
        field: TypeHandle,
    ) -> Value {
        let pointer = PointerType::generic(ctx, field);
        let made = StructGepOp::new(ctx, container, index, pointer).get_operation();
        self.define(ctx, op, made)
    }

    /// `pop.offset` of the element pointer `first` by the signed index
    /// `index` holds: as it is when it is an `Int`'s storage, cast from an
    /// `Index`, or the storage of a struct over it.
    fn offset(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        first: Value,
        index: Value,
    ) -> Result<Value> {
        let int = closed_type(ctx, &storage_ty(&Ty::int()));
        let index_ty = index.get_type(ctx);
        let delta = if same_type(ctx, index_ty, int) {
            index
        } else if isa::<IndexType>(ctx, index_ty) {
            let made = builtin_cast(ctx, index, int, false);
            self.define(ctx, op, made)
        } else if simd_storage(ctx, index_ty).is_some_and(|held| same_type(ctx, held, int)) {
            let made = FieldGetOp::new(ctx, index, MLIR_VALUE_FIELD, int).get_operation();
            self.define(ctx, op, made)
        } else {
            let register = value_register(ctx, index).map_or_else(
                |_| format!("`{}`", spelled_type(ctx, index_ty)),
                |reg| format!("%r{reg}"),
            );
            return Err(refusal(
                ctx,
                op,
                &format!(" indexed by the register {register}"),
            ));
        };
        let pointer = first.get_type(ctx);
        let made = OffsetOp::new(ctx, vec![first, delta], pointer).get_operation();
        Ok(self.define(ctx, op, made))
    }

    /// Put `made` before `op`, located at it with no span, naming its one
    /// result, which it returns.
    pub(super) fn define(
        &mut self,
        ctx: &Context,
        op: Ptr<Operation>,
        made: Ptr<Operation>,
    ) -> Value {
        let value = self.rewriter.define_unspanned(ctx, op, made);
        made.insert_before(ctx, op);
        value
    }
}

/// The index attribute the subscript `index` holds, a known position or a
/// parameter the elaborator closes, as upstream's `lit.ref.pack.get` takes
/// its index: the constant defining it, read by [`index_constant`].
fn index_attr(ctx: &Context, index: Value) -> Option<GepIndex> {
    let constant = index
        .defining_op()
        .and_then(|op| Operation::get_op::<ParamConstantOp>(op, ctx))?
        .constant(ctx)?;
    index_constant(ctx, &constant)
}

/// The elements of the tuple or the pack `ty`.
fn pack_elements(ctx: &Context, ty: TypeHandle) -> Option<Vec<TypeHandle>> {
    positional_elements(ctx, ty).filter(|_| !isa::<VariantType>(ctx, ty))
}

/// `lower-memory`'s refusal of `op`, an access, a destroy, or a reference, for
/// `what`: the op's name, then `what`.
pub(super) fn refusal(ctx: &Context, op: Ptr<Operation>, what: &str) -> Error {
    let place = carried_place(ctx, op).is_some();
    let mnemonic = if Operation::is_op::<RefMakeOp>(op, ctx) {
        "ref.make"
    } else if Operation::is_op::<RefLoadOp>(op, ctx) {
        if place { "place.load" } else { "ref.read" }
    } else if Operation::is_op::<LoadConsumeOp>(op, ctx) {
        "place.move"
    } else if Operation::is_op::<RefStoreOp>(op, ctx) {
        if place { "place.store" } else { "ref.write" }
    } else if Operation::is_op::<LoadOp>(op, ctx) {
        "pop.load"
    } else if Operation::is_op::<StoreOp>(op, ctx) {
        "pop.store"
    } else if place {
        "drop.place"
    } else {
        "drop.var"
    };
    input_error!(op.deref(ctx).loc(), "lower-memory: {mnemonic}{what}")
}
