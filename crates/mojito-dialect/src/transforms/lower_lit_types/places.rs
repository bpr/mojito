//! A place's address in `lower-lit`'s type phase, MIR's `place_address`:
//! upstream's `LowerLIT` making each `lit.ref.struct.ger` a
//! `kgen.struct.gep` (`LowerLIT.cpp:2196`).
//!
//! The chain of steps from a place's root slot to the reference an access
//! or a destroy reads becomes, from the slot's address, a `kgen.struct_gep`
//! per field or element, a `pop.array_gep` per array element, a
//! `pop.offset` per element at a run-time index (after a `pop.load` of the
//! stored pointer a subscript of a `Pointer` reads through), a
//! `pop.variant_bitcast` per alternative's payload, and a `kgen.rebind`
//! per rebind to another type, the address retyped to each step's
//! container first. A place reached through a reference, or rooted at a
//! reference binding, is R3269's, which the phase refuses first.

use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::input_error;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::{Error, Result};
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_mir::mir::{Const, field_index, index_constant, spreads_open_pack};
use mojito_types::ct::MLIR_VALUE_FIELD;
use mojito_types::types::{FieldIndex, Ty, TyKind, storage_ty};

use super::{Walk, kgen_pointer};
use crate::export::value_register;
use crate::import::builtin_cast;
use crate::kgen::comptime::RebindOp;
use crate::kgen::constant::{ParamConstantOp, export_constant, import_constant};
use crate::kgen::memory::{GepIndex, StructGepOp, gep_index};
use crate::kgen::param::export_param;
use crate::lit::var::{GerElement, LoadConsumeOp, RefLoadOp, RefStoreOp, RefStructGerOp};
use crate::mojito::aggregate::FieldGetOp;
use crate::mojito::slot::{PayloadProject, RefProjectOp, carried_place, is_place_step, referent};
use crate::pop::memory::{ArrayGepOp, LoadOp};
use crate::pop::scalar::OffsetOp;
use crate::pop::variant::VariantBitcastOp;
use crate::types::import_type;

impl Walk<'_, '_> {
    /// The address the place `reference` reaches, a `!kgen.pointer`,
    /// beside the type of the storage there, with the ops computing it put
    /// before `op`, the access or destroy reading it, and named in MIR's
    /// order: the root slot's address, then each step's lowering.
    pub(super) fn place_address(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        reference: Value,
    ) -> Result<(Value, Ty)> {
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
        let mut ty = self.slots[var].storage.0.clone();
        let mut address = self.address(ctx, op, var)?;
        for step in steps.into_iter().rev() {
            address = self.pointer_in(ctx, op, address, &ty, None)?;
            let result = step.deref(ctx).get_result(0).get_type(ctx);
            let recorded = referent(ctx, result).map_or_else(
                || input_err!(op.deref(ctx).loc(), "a place's step is no reference"),
                |referent| self.types.export(ctx, referent),
            )?;
            (address, ty) = self.step_address(ctx, op, step, (address, ty), recorded)?;
        }
        let address = self.pointer_in(ctx, op, address, &ty, None)?;
        Ok((address, ty))
    }

    /// The address and type `step` reaches from `address`, a
    /// `!kgen.pointer` to `ty`, the step recording `recorded`.
    fn step_address(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        step: Ptr<Operation>,
        (address, ty): (Value, Ty),
        recorded: Ty,
    ) -> Result<(Value, Ty)> {
        if let Some(ger) = Operation::get_op::<RefStructGerOp>(step, ctx) {
            return match ger.element(ctx) {
                Some(GerElement::Field(field)) => {
                    let (index, field_ty) = field_index(self.declarations, &ty, &field)
                        .map_err(|what| refusal(ctx, op, &what))?;
                    let address = self.struct_gep(
                        ctx,
                        op,
                        address,
                        GepIndex::Known(index as u64),
                        &field_ty,
                    )?;
                    // An instance erasing an argument declares a pointer
                    // field's pointee as `None`; the place records the
                    // pointee a subscript through the field strides by.
                    let ty = if field_ty.kind().is_pointer_layout() && recorded.is_pointer_layout()
                    {
                        recorded
                    } else {
                        field_ty
                    };
                    Ok((address, ty))
                }
                Some(GerElement::Index(GepIndex::Known(index))) => {
                    let index = usize::try_from(index).unwrap_or(usize::MAX);
                    self.element_address(ctx, op, address, &ty, index)
                }
                Some(GerElement::Index(GepIndex::Expr(attr))) => {
                    let expr = export_param(ctx, self.types.params(), &attr)?;
                    let index = expr
                        .as_i64()
                        .and_then(|known| usize::try_from(known).ok())
                        .map_or_else(|| FieldIndex::Expr(expr), FieldIndex::Known);
                    let index = GepIndex::import(ctx, &index)?;
                    let address = self.struct_gep(ctx, op, address, index, &recorded)?;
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
                let TyKind::Variant(alternatives) = ty.kind() else {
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
                        .cloned()
                        .ok_or_else(|| {
                            refusal(
                                ctx,
                                op,
                                &format!(" of the absent Variant alternative {tag}"),
                            )
                        })?,
                    GepIndex::Expr(_) => recorded,
                };
                let pointer = import_type(ctx, &kgen_pointer(selected.clone()))?;
                let made = VariantBitcastOp::new(ctx, address, index, pointer).get_operation();
                Ok((self.define(ctx, op, made), selected))
            }
            Some(PayloadProject::Rebind) if recorded != ty => {
                let address = self.rebind_address(ctx, op, address, &recorded)?;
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
        (address, ty): (Value, Ty),
        index: Value,
        recorded: Ty,
    ) -> Result<(Value, Ty)> {
        if let TyKind::Tuple(elements) | TyKind::RuntimePack(elements) = ty.kind() {
            let open = spreads_open_pack(elements);
            match self.index_attr(ctx, index)? {
                Some(FieldIndex::Known(element)) if !open && element < elements.len() => {
                    return self.element_address(ctx, op, address, &ty, element);
                }
                // An element at a parameter index, or of a pack whose
                // length is still open, is the type the place records, at
                // the index the elaborator closes, as upstream's
                // `lit.ref.pack.get`.
                Some(attr) if open || attr.is_symbolic() => {
                    let attr = GepIndex::import(ctx, &attr)?;
                    let address = self.struct_gep(ctx, op, address, attr, &recorded)?;
                    return Ok((address, recorded));
                }
                _ if open => {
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
            let element = elements.first().cloned().unwrap_or(recorded);
            if elements.iter().any(|other| *other != element) {
                return Err(refusal(
                    ctx,
                    op,
                    " of a heterogeneous pack's element by a run-time index",
                ));
            }
            let first = self.pointer_in(ctx, op, address, &element, None)?;
            let address = self.offset(ctx, op, first, index)?;
            return Ok((address, element));
        }
        let Some((element, _)) = ty.pointer_layout() else {
            return Err(refusal(ctx, op, &format!(" subscripting `{ty}`")));
        };
        let element = element.clone();
        let stored_type = import_type(ctx, &ty)?;
        let load = LoadOp::new(ctx, address, stored_type).get_operation();
        let stored = self.define(ctx, op, load);
        let first = self.pointer_in(ctx, op, stored, &element, None)?;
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
        ty: &Ty,
        index: usize,
    ) -> Result<(Value, Ty)> {
        match ty.kind() {
            TyKind::PopArray { size, element } => {
                if size
                    .known()
                    .is_none_or(|size| u64::try_from(index).is_ok_and(|index| index >= size))
                {
                    return Err(refusal(
                        ctx,
                        op,
                        &format!(" of the element {index} of `{ty}`"),
                    ));
                }
                let element = element.clone();
                let int = import_type(ctx, &storage_ty(&Ty::int()))?;
                let k = Const::Int(i64::try_from(index).unwrap_or(i64::MAX));
                let constant = import_constant(ctx, &k, int)?;
                let made = ParamConstantOp::new(ctx, constant, int).get_operation();
                let constant = self.define(ctx, op, made);
                let pointer = import_type(ctx, &kgen_pointer(element.clone()))?;
                let made = ArrayGepOp::new(ctx, address, constant, pointer).get_operation();
                Ok((self.define(ctx, op, made), element))
            }
            TyKind::Tuple(elements) | TyKind::RuntimePack(elements) => {
                if spreads_open_pack(elements) {
                    return Err(refusal(
                        ctx,
                        op,
                        &format!(" of an element of the open pack `{ty}`"),
                    ));
                }
                let element = elements.get(index).cloned().ok_or_else(|| {
                    refusal(ctx, op, &format!(" of the element {index} of `{ty}`"))
                })?;
                let index = GepIndex::Known(index as u64);
                let address = self.struct_gep(ctx, op, address, index, &element)?;
                Ok((address, element))
            }
            _ => Err(refusal(ctx, op, &format!(" of an element of `{ty}`"))),
        }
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
        rebound: &Ty,
    ) -> Result<Value> {
        let ty = self.types.export(ctx, address.get_type(ctx))?;
        let Some((_, space)) = ty.kind().address_parts() else {
            return Err(refusal(ctx, op, &format!(" rebinding the address `{ty}`")));
        };
        let pointer = import_type(ctx, &Ty::kgen_pointer(rebound.clone(), space))?;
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
        field: &Ty,
    ) -> Result<Value> {
        let pointer = import_type(ctx, &kgen_pointer(field.clone()))?;
        let made = StructGepOp::new(ctx, container, index, pointer).get_operation();
        Ok(self.define(ctx, op, made))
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
        let storage = storage_ty(&Ty::int());
        let index_ty = self.types.export(ctx, index.get_type(ctx))?;
        let delta = if index_ty == storage {
            index
        } else if matches!(index_ty.kind(), TyKind::Index) {
            let int = import_type(ctx, &storage)?;
            let made = builtin_cast(ctx, index, int, false);
            self.define(ctx, op, made)
        } else if storage_ty(&index_ty) == storage {
            let int = import_type(ctx, &storage)?;
            let made = FieldGetOp::new(ctx, index, MLIR_VALUE_FIELD, int).get_operation();
            self.define(ctx, op, made)
        } else {
            let register = value_register(ctx, index)
                .map_or_else(|_| format!("`{index_ty}`"), |reg| format!("%r{reg}"));
            return Err(refusal(
                ctx,
                op,
                &format!(" indexed by the register {register}"),
            ));
        };
        let pointer: TypeHandle = first.get_type(ctx);
        let made = OffsetOp::new(ctx, vec![first, delta], pointer).get_operation();
        Ok(self.define(ctx, op, made))
    }

    /// The index attribute the subscript `index` holds, a known position
    /// or a parameter the elaborator closes, as upstream's
    /// `lit.ref.pack.get` takes its index: the constant defining it, read
    /// as MIR reads a `const` ([`index_constant`]).
    fn index_attr(&self, ctx: &Context, index: Value) -> Result<Option<FieldIndex>> {
        let Some(constant) = index
            .defining_op()
            .and_then(|op| Operation::get_op::<ParamConstantOp>(op, ctx))
            .and_then(|constant| constant.constant(ctx))
        else {
            return Ok(None);
        };
        let k = export_constant(ctx, self.types.params(), &constant)?;
        Ok(index_constant(&k))
    }

    /// Put `made` before `op`, located at it with no span, naming its one
    /// result, which it returns.
    fn define(&mut self, ctx: &Context, op: Ptr<Operation>, made: Ptr<Operation>) -> Value {
        let value = self.rewriter.define_unspanned(ctx, op, made);
        made.insert_before(ctx, op);
        value
    }
}

/// `lower-memory`'s refusal of `op`, a place's access or destroy, for
/// `what`, worded as MIR's: the instruction's mnemonic, then `what`.
pub(super) fn refusal(ctx: &Context, op: Ptr<Operation>, what: &str) -> Error {
    let mnemonic = if Operation::is_op::<RefLoadOp>(op, ctx) {
        "place.load"
    } else if Operation::is_op::<LoadConsumeOp>(op, ctx) {
        "place.move"
    } else if Operation::is_op::<RefStoreOp>(op, ctx) {
        "place.store"
    } else if carried_place(ctx, op).is_some() {
        "drop.place"
    } else {
        "drop.var"
    };
    input_error!(op.deref(ctx).loc(), "lower-memory: {mnemonic}{what}")
}
