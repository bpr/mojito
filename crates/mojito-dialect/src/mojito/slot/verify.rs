//! What a place, and each access of it, is held to.
//!
//! An op's own verifier compares its types and attributes, as upstream's
//! `RefStructGEROp::verify` (`LITOps.cpp`), `VariantBitcastOp::verify`
//! (`POPOps.cpp`), and the `ReferenceElementType` constraint on
//! `lit.ref.load`, `lit.load.consume`, and `lit.ref.store` (`LITOps.td`)
//! do: [`verify_element_step`], [`verify_projected_step`],
//! [`verify_loaded`], and [`verify_stored`]. What a declaration of the
//! module or its package decides is a symbol use's, as
//! `RefStructGEROp::verifySymbolUses` decides a field and its type:
//! [`verify_place_uses`].
//!
//! `mojito.place` and `mojito.loans` have no upstream counterpart. They
//! name a function's slots, which that walk holds, so it judges them too.
//!
//! Types are compared by [`types_compatible`], where upstream's are equal,
//! but for the types a place records of itself, a dynamic index, and a
//! read through a reference that is no place's.

use std::collections::HashMap;

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::{OneResultInterface, SingleBlockRegionInterface};
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_checked::declarations::{Declarations, Signature};
use mojito_ir::type_facts::{
    ReferenceCapability, ReferencePermission, contains_runtime_pack, indexed_place_element_types,
    reference_capability, reference_record, storage_element_types, types_compatible,
};
use mojito_types::types::{Ty, TyKind};

use super::{
    ATTR_KEY_MOJITO_SLOTS, PayloadIntrinsic, PayloadProject, PlaceAttr, RefMakeOp, RefProjectOp,
    SlotsAttr, StorageGetOp, VarStoreAttr, carried_place, is_place_step, is_slot, place_root,
    referent,
};
use crate::export::slot_values;
use crate::hlcf::interfaces::op_name;
use crate::kgen::call::{CallIndirectOp, CallOp, CallParamOp};
use crate::kgen::memory::{GepIndex, gep_index};
use crate::kgen::ops::{FuncOp, GeneratorOp, Signature as OpSignature};
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::lit::ops::TryOp;
use crate::lit::var::{GerElement, RefStructGerOp, VarDeclOp};
use crate::mojito::call::CallMethodOp;
use crate::mojito::lifecycle::verify::verify_member_use;
use crate::mojito::lifecycle::{DestroyOp, DropRegOp};
use crate::mojito::loan::{LoanOperands, LoansEstablishOp};
use crate::mojito::{ATTR_KEY_MOJITO_BODY, BodyAttr, PayloadErrorSlot};
use crate::types::{ExportContext, export_type};

/// A `lit.ref_struct_ger` to an element by its index steps off storage
/// that has it, to the element's type. One at a parameter index, whose
/// field and type only an instance knows, steps off a struct, or a type
/// parameter standing for one. A field by its name is its struct's
/// declaration's to judge ([`verify_place_uses`]).
pub fn verify_element_step(ctx: &Context, op: RefStructGerOp, element: &GerElement) -> Result<()> {
    let GerElement::Index(index) = element else {
        return Ok(());
    };
    let params = ExportContext::default();
    let step = Step::of(ctx, &params, op.get_operation())?;
    let base = &step.base;
    let GepIndex::Known(index) = index else {
        let selects = base.kind().as_non_simd_struct().is_some()
            || matches!(
                base.kind(),
                TyKind::Param { .. } | TyKind::Dependent(_) | TyKind::SelfType
            );
        return if selects {
            Ok(())
        } else {
            step.refuse(&format!(
                "selects a field at a parameter index of a {base}, no struct or type parameter"
            ))
        };
    };
    let index = usize::try_from(*index).unwrap_or(usize::MAX);
    let (declared, count) = match base.kind() {
        TyKind::Tuple(elements) => (elements.get(index), Some(elements.len())),
        TyKind::PopArray { size, element } => {
            let count = size.known().and_then(|size| usize::try_from(size).ok());
            let held = count.is_none_or(|count| index < count);
            (held.then_some(element), count)
        }
        _ => {
            return step.refuse(&format!(
                "selects element {index} of a {base}, no tuple or array"
            ));
        }
    };
    match declared {
        None => step.refuse(&format!(
            "selects element {index} of a {base}, which has {}",
            count.unwrap_or_default()
        )),
        Some(declared) => step.verify_result(&format!("element {index}"), declared),
    }
}

/// What the loading op `op` reads through its reference.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Loaded {
    /// A slot's own value, a `ref` binding's reference included.
    Slot,
    /// The storage a place designates.
    Place,
    /// The referent of a reference that is no place's.
    Referent,
}

/// The result of `op`, which reads `loaded` through `reference`, has the
/// type of what it reads, as upstream's `ReferenceElementType` types a
/// `lit.ref.load`'s result.
pub fn verify_loaded(
    ctx: &Context,
    op: Ptr<Operation>,
    reference: Value,
    loaded: Loaded,
) -> Result<()> {
    let params = ExportContext::default();
    let held = match loaded {
        Loaded::Place => designated_type(ctx, &params, reference)?,
        Loaded::Slot | Loaded::Referent => referent_type(ctx, &params, reference)?,
    };
    let result = op.deref(ctx).get_result(0).get_type(ctx);
    let result = export_type(ctx, &params, result)?;
    let holds = match loaded {
        Loaded::Referent => result == held,
        Loaded::Slot | Loaded::Place => types_compatible(&result, &held),
    };
    if holds {
        Ok(())
    } else {
        refuse(
            ctx,
            op,
            &format!("reads a {result} through a reference to {held}"),
        )
    }
}

/// How a `lit.ref_store` writes through its reference.
#[derive(Clone, Copy)]
pub enum Stored<'a> {
    /// The definition of a slot.
    Slot(&'a VarStoreAttr),
    /// The storage a place designates.
    Place,
    /// The referent of a reference that is no place's.
    Referent,
}

/// `op` writes `value` through `reference` as `stored`: a value of the
/// type of the storage it writes, through a reference that may be written.
/// A definition in place writes a result of the call before it.
pub fn verify_stored(
    ctx: &Context,
    op: Ptr<Operation>,
    value: Value,
    reference: Value,
    stored: Stored<'_>,
) -> Result<()> {
    let params = ExportContext::default();
    let found = export_type(ctx, &params, value.get_type(ctx))?;
    let into = |held: &Ty| {
        refuse(
            ctx,
            op,
            &format!("writes a {found} through a reference to {held}"),
        )
    };
    match stored {
        Stored::Place => {
            let held = designated_type(ctx, &params, reference)?;
            // Storage of a reference type takes a reference, or a value
            // written through the one it holds.
            let written = types_compatible(&found, &held)
                || reference_record(&held)
                    .is_some_and(|inner| types_compatible(&found, &inner.referent));
            if written { Ok(()) } else { into(&held) }
        }
        Stored::Referent => {
            let ty = export_type(ctx, &params, reference.get_type(ctx))?;
            let Some(capability) = reference_capability(&ty) else {
                return Ok(());
            };
            if !capability.permission.allows_write() {
                return refuse(
                    ctx,
                    op,
                    &format!("writes through a {ty}, which is immutable"),
                );
            }
            if types_compatible(&found, capability.target) {
                Ok(())
            } else {
                into(capability.target)
            }
        }
        Stored::Slot(VarStoreAttr {
            binding_ty,
            in_place,
        }) => {
            if let OptionalType::Some(binding) = binding_ty {
                let binding = export_type(ctx, &params, *binding)?;
                let slot = referent_type(ctx, &params, reference)?;
                if !types_compatible(&found, &binding) {
                    return refuse(ctx, op, &format!("binds a {found} as a {binding}"));
                }
                if !types_compatible(&binding, &slot) {
                    return refuse(
                        ctx,
                        op,
                        &format!("binds a {binding} to a slot holding a {slot}"),
                    );
                }
            }
            if *in_place && !follows_its_producer(ctx, op, value) {
                return refuse(
                    ctx,
                    op,
                    "binds in place a value the call before it does not return",
                );
            }
            Ok(())
        }
    }
}

/// The slot `decl` declares holds a reference when it binds one.
pub fn verify_declared_binding(ctx: &Context, decl: VarDeclOp) -> Result<()> {
    let params = ExportContext::default();
    let slot = decl.get_result(ctx);
    if !binds_reference(ctx, slot) {
        return Ok(());
    }
    let held = referent_type(ctx, &params, slot)?;
    if reference_record(&held).is_some() {
        Ok(())
    } else {
        refuse(
            ctx,
            decl.get_operation(),
            &format!("binds a reference, but holds a {held}"),
        )
    }
}

/// Check each place a body of `module` names, and each value it types,
/// against the function's slots and `declarations`, those of the module
/// and of the package it links, their expressions in `params`.
///
/// They say which field a step names and its type at its struct's
/// arguments, what a `mojito.place` and a `mojito.loans` record of their
/// places, what a `mojito.ref_make` may refer to and whether it may be
/// written through, which member a copy, a move, or a death runs
/// ([`verify_member_use`]), that an error slot named by its number is one
/// the body keeps, and that no `RuntimePack` leaves a signature.
pub fn verify_place_uses(
    ctx: &Context,
    params: &ExportContext,
    module: ModuleOp,
    declarations: &Declarations,
) -> Result<()> {
    let mut packs = HashMap::new();
    for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        let entry = Operation::get_op::<GeneratorOp>(op, ctx)
            .map(|generator| generator.body(ctx))
            .or_else(|| Operation::get_op::<FuncOp>(op, ctx).map(|func| func.body(ctx)));
        let Some(entry) = entry else {
            continue;
        };
        let symbol = OpSignature::of(ctx, op)?.symbol;
        let body = Body {
            ctx,
            params,
            declarations,
            signature: declarations.signature(&symbol),
            slots: body_slots(ctx, params, op, entry, &symbol)?,
        };
        body.verify_slots(op)?;
        body.verify_beneath(op, &mut packs)?;
    }
    Ok(())
}

/// A subscript step takes an `Int` into storage a step indexes, to an
/// element's type or, of a reference element, its referent's, and an
/// alternative's payload step is off a variant that has the alternative,
/// to its type. A rebind's two types may differ until it elaborates.
pub(super) fn verify_projected_step(
    ctx: &Context,
    op: RefProjectOp,
    project: PayloadProject,
) -> Result<()> {
    let operation = op.get_operation();
    let params = ExportContext::default();
    match project {
        PayloadProject::Rebind => Ok(()),
        PayloadProject::Index => {
            let step = Step::of(ctx, &params, operation)?;
            let index = operation.deref(ctx).get_operand(1).get_type(ctx);
            let index = export_type(ctx, &params, index)?;
            if index != Ty::int() {
                return step.refuse(&format!("subscripts by a {index}, not an Int"));
            }
            let Some(elements) = indexed_place_element_types(&step.base) else {
                return step.refuse(&format!(
                    "subscripts a {}, which no step indexes",
                    step.base
                ));
            };
            // An empty pack's instance keeps no element type: its every
            // index is out of range.
            let selects = elements.is_empty()
                || elements.iter().any(|element| {
                    types_compatible(&step.result, element)
                        || reference_record(element).is_some_and(|reference| {
                            types_compatible(&step.result, &reference.referent)
                        })
                });
            if selects {
                Ok(())
            } else {
                step.refuse(&format!(
                    "refers to a {}, no element of a {}",
                    step.result, step.base
                ))
            }
        }
        PayloadProject::Variant => {
            let step = Step::of(ctx, &params, operation)?;
            let TyKind::Variant(alternatives) = step.base.kind() else {
                return step.refuse(&format!(
                    "selects an alternative of a {}, no variant",
                    step.base
                ));
            };
            let Some(GepIndex::Known(index)) = gep_index(ctx, operation) else {
                return Ok(());
            };
            let declared = usize::try_from(index)
                .ok()
                .and_then(|index| alternatives.get(index));
            match declared {
                None => step.refuse(&format!(
                    "selects alternative {index} of a {}, which has {}",
                    step.base,
                    alternatives.len()
                )),
                Some(declared) => step.verify_result(&format!("alternative {index}"), declared),
            }
        }
    }
}

/// `op` reads its `intrinsic` storage: its base is that storage, its index
/// an `Int`, and its result an element, or a reference element's referent.
pub(super) fn verify_storage_read(
    ctx: &Context,
    op: StorageGetOp,
    intrinsic: PayloadIntrinsic,
) -> Result<()> {
    let params = ExportContext::default();
    let operation = op.get_operation();
    let ty = |value: Value| export_type(ctx, &params, value.get_type(ctx));
    let (base, index) = {
        let operation = operation.deref(ctx);
        (operation.get_operand(0), operation.get_operand(1))
    };
    let (base, index, result) = (ty(base)?, ty(index)?, ty(op.get_result(ctx))?);
    if index != Ty::int() {
        return refuse(ctx, operation, &format!("reads at a {index}, not an Int"));
    }
    let Some(elements) = storage_element_types(intrinsic.export(), &base) else {
        return refuse(
            ctx,
            operation,
            &format!("reads a {base}, which is no {intrinsic:?}"),
        );
    };
    let holds = elements.is_empty()
        || elements.iter().any(|element| {
            types_compatible(&result, element)
                || reference_record(element)
                    .is_some_and(|reference| types_compatible(&result, &reference.referent))
        });
    if holds {
        Ok(())
    } else {
        refuse(
            ctx,
            operation,
            &format!("reads a {result}, no element of a {base}"),
        )
    }
}

/// The type of the storage the place reference `reference` designates,
/// which the next step applies to: its referent, or, of the slot of a
/// `ref` binding, the referent of the reference the slot holds.
fn designated_type(ctx: &Context, params: &ExportContext, reference: Value) -> Result<Ty> {
    let held = referent_type(ctx, params, reference)?;
    Ok(match reference_record(&held) {
        Some(bound) if binds_reference(ctx, reference) => bound.referent.clone(),
        _ => held,
    })
}

/// The type `reference`, a `!lit.ref`, refers to.
fn referent_type(ctx: &Context, params: &ExportContext, reference: Value) -> Result<Ty> {
    let ty = reference.get_type(ctx);
    export_type(ctx, params, referent(ctx, ty).unwrap_or(ty))
}

/// Whether `value` is the slot of a `ref` binding, by its `mojito.var` or
/// its generator's `mojito.slots`.
fn binds_reference(ctx: &Context, value: Value) -> bool {
    if let Some(op) = value.defining_op() {
        return Operation::get_op::<VarDeclOp>(op, ctx)
            .and_then(|decl| decl.var(ctx))
            .is_some_and(|var| var.0.ref_binding);
    }
    if !is_slot(ctx, value) {
        return false;
    }
    let Some(block) = value.defining_block() else {
        return false;
    };
    let block = block.deref(ctx);
    let position = block.arguments().position(|argument| argument == value);
    let bound = |position: usize| {
        let parent = block.get_parent_op(ctx)?;
        let parent = parent.deref(ctx);
        let slots = parent.attributes.get::<SlotsAttr>(&ATTR_KEY_MOJITO_SLOTS)?;
        slots.0.get(position).map(|slot| slot.ref_binding)
    };
    position.and_then(bound).unwrap_or(false)
}

/// Whether `value` is a result of the op before `op` in its block, a call,
/// past the ends and place steps between them.
fn follows_its_producer(ctx: &Context, op: Ptr<Operation>, value: Value) -> bool {
    let mut before = op.deref(ctx).get_prev();
    while let Some(at) = before {
        let passed = is_place_step(ctx, at)
            || Operation::is_op::<DropRegOp>(at, ctx)
            || Operation::is_op::<DestroyOp>(at, ctx);
        if !passed {
            let calls = Operation::is_op::<CallOp>(at, ctx)
                || Operation::is_op::<CallIndirectOp>(at, ctx)
                || Operation::is_op::<CallParamOp>(at, ctx)
                || Operation::is_op::<CallMethodOp>(at, ctx);
            return calls && value.defining_op() == Some(at);
        }
        before = at.deref(ctx).get_prev();
    }
    false
}

fn refuse<T>(ctx: &Context, op: Ptr<Operation>, finding: &str) -> Result<T> {
    verify_err!(op.deref(ctx).loc(), "`{}` {finding}", op_name(ctx, op))
}

/// The slots of the body of `function`, whose entry block is `entry`: none
/// for a body that keeps none.
fn body_slots(
    ctx: &Context,
    params: &ExportContext,
    function: Ptr<Operation>,
    entry: Ptr<BasicBlock>,
    symbol: &str,
) -> Result<Vec<Slot>> {
    let kept = function
        .deref(ctx)
        .attributes
        .get::<SlotsAttr>(&ATTR_KEY_MOJITO_SLOTS)
        .cloned();
    let Some(kept) = kept else {
        return Ok(Vec::new());
    };
    slot_values(ctx, entry, &kept, symbol)?
        .into_iter()
        .map(|(value, var)| {
            Ok(Slot {
                value,
                ty: referent_type(ctx, params, value)?,
                ref_binding: var.ref_binding,
                name: var.name,
            })
        })
        .collect()
}

/// A place's step: the storage it is off, and what it refers to.
struct Step<'a> {
    ctx: &'a Context,
    op: Ptr<Operation>,
    base: Ty,
    result: Ty,
}

impl<'a> Step<'a> {
    fn of(ctx: &'a Context, params: &ExportContext, op: Ptr<Operation>) -> Result<Self> {
        let (base, result) = {
            let operation = op.deref(ctx);
            (operation.get_operand(0), operation.get_result(0))
        };
        Ok(Self {
            ctx,
            op,
            base: designated_type(ctx, params, base)?,
            result: referent_type(ctx, params, result)?,
        })
    }

    /// The step refers to a value of the type `declared` of the `selected`
    /// part of its base.
    fn verify_result(&self, selected: &str, declared: &Ty) -> Result<()> {
        if types_compatible(&self.result, declared) {
            Ok(())
        } else {
            self.refuse(&format!(
                "refers to a {}, but {selected} of its {} is a {declared}",
                self.result, self.base
            ))
        }
    }

    fn refuse<T>(&self, finding: &str) -> Result<T> {
        refuse(self.ctx, self.op, finding)
    }
}

/// One of a body's slots.
struct Slot {
    value: Value,
    name: String,
    /// The type of the value it holds, a `ref` binding's a reference.
    ty: Ty,
    ref_binding: bool,
}

impl Slot {
    /// The type of the storage the whole slot designates
    /// ([`designated_type`]).
    fn designated(&self) -> &Ty {
        reference_record(&self.ty)
            .filter(|_| self.ref_binding)
            .map_or(&self.ty, |bound| &bound.referent)
    }
}

/// A place as an op records it, its root found by its steps.
struct Place {
    slot: usize,
    /// Each step's referent, and whether it subscripts.
    steps: Vec<(bool, Ty)>,
    ty: Ty,
    /// The slot of the reference the place is accessed through.
    through: Option<usize>,
}

/// One body, its slots, and the declarations its places are judged
/// against.
struct Body<'a> {
    ctx: &'a Context,
    params: &'a ExportContext,
    declarations: &'a Declarations,
    signature: Signature<'a>,
    slots: Vec<Slot>,
}

impl Body<'_> {
    /// Each parameter slot of `function` that binds a reference holds one,
    /// no slot holds a `RuntimePack`, and `function`'s error slot is one of
    /// them when it is no register.
    fn verify_slots(&self, function: Ptr<Operation>) -> Result<()> {
        let error_slot = function
            .deref(self.ctx)
            .attributes
            .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
            .map(|body| body.error_slot);
        self.verify_error_slots(function, error_slot.as_slice())?;
        for slot in &self.slots {
            if slot.ref_binding && reference_record(&slot.ty).is_none() {
                return refuse(
                    self.ctx,
                    function,
                    &format!(
                        "binds a reference to its slot `{}`, which holds a {}",
                        slot.name, slot.ty
                    ),
                );
            }
            if contains_runtime_pack(&slot.ty) {
                return refuse(
                    self.ctx,
                    function,
                    &format!(
                        "holds a {} in its slot `{}`, a type only a signature has",
                        slot.ty, slot.name
                    ),
                );
            }
        }
        Ok(())
    }

    /// Each error slot `op` names by its number is one the body keeps, as
    /// upstream's `findNearestErrorSlot` returns a `lit.var.decl` in scope.
    fn verify_error_slots(&self, op: Ptr<Operation>, named: &[PayloadErrorSlot]) -> Result<()> {
        let missing = named.iter().find_map(|slot| match slot {
            PayloadErrorSlot::Var(var) if *var as usize >= self.slots.len() => Some(var),
            _ => None,
        });
        missing.map_or(Ok(()), |var| {
            self.refuse(
                op,
                &format!("names slot ${var} its error slot, which its body does not keep"),
            )
        })
    }

    /// Check each place an op beneath `op` names, and each result it has;
    /// `packs` says of each type already seen whether it holds a
    /// `RuntimePack`.
    fn verify_beneath(
        &self,
        op: Ptr<Operation>,
        packs: &mut HashMap<TypeHandle, bool>,
    ) -> Result<()> {
        let ctx = self.ctx;
        for region in op.deref(ctx).regions() {
            for block in region.deref(ctx).iter(ctx) {
                for inner in block.deref(ctx).iter(ctx) {
                    self.verify_results(inner, packs)?;
                    self.verify_op(inner)?;
                    verify_member_use(ctx, self.params, self.declarations, inner)?;
                    self.verify_beneath(inner, packs)?;
                }
            }
        }
        Ok(())
    }

    fn verify_results(
        &self,
        op: Ptr<Operation>,
        packs: &mut HashMap<TypeHandle, bool>,
    ) -> Result<()> {
        for result in op.deref(self.ctx).results() {
            let handle = result.get_type(self.ctx);
            let holds = if let Some(holds) = packs.get(&handle) {
                *holds
            } else {
                let holds = contains_runtime_pack(&export_type(self.ctx, self.params, handle)?);
                packs.insert(handle, holds);
                holds
            };
            if holds {
                let ty = export_type(self.ctx, self.params, handle)?;
                return self.refuse(op, &format!("yields a {ty}, a type only a signature has"));
            }
        }
        Ok(())
    }

    fn verify_op(&self, op: Ptr<Operation>) -> Result<()> {
        let ctx = self.ctx;
        if let Some(ger) = Operation::get_op::<RefStructGerOp>(op, ctx) {
            return match ger.element(ctx) {
                Some(GerElement::Field(field)) => self.verify_field(op, &field),
                _ => Ok(()),
            };
        }
        if let Some(establish) = Operation::get_op::<LoansEstablishOp>(op, ctx) {
            return self.verify_loans(establish);
        }
        if let Some(handlers) = Operation::get_op::<TryOp>(op, ctx) {
            let slots = handlers.error_slots(ctx);
            return slots.map_or(Ok(()), |slots| self.verify_error_slots(op, &slots.0));
        }
        let Some(recorded) = carried_place(ctx, op) else {
            return Ok(());
        };
        let make = Operation::get_op::<RefMakeOp>(op, ctx);
        let operand = accessed(ctx, op);
        let place = self.place(op, operand, &recorded)?;
        match make {
            Some(make) => self.verify_reference(make, &place),
            None => Ok(()),
        }
    }

    /// Upstream's `verifyStructFieldAndType`: the step `op` is off a struct
    /// that declares `field`, to its type at the struct's arguments.
    fn verify_field(&self, op: Ptr<Operation>, field: &str) -> Result<()> {
        let step = Step::of(self.ctx, self.params, op)?;
        let base = &step.base;
        let declared = self
            .declarations
            .struct_instance(base)
            .is_some_and(|(declaration, _)| {
                declaration.fields.iter().any(|(name, _)| name == field)
            });
        if !declared {
            return step.refuse(&format!(
                "selects `{field}`, which no struct declares of its base, a {base}"
            ));
        }
        let fields = self.declarations.field_types(base);
        let declared = fields
            .iter()
            .flat_map(|fields| fields.iter())
            .find(|(name, _)| name == field);
        match declared {
            Some((_, declared)) => step.verify_result(&format!("field `{field}`"), declared),
            None => step.refuse(&format!(
                "selects `{field}` of a {base}, whose arguments are not its struct's"
            )),
        }
    }

    /// The reference `make` makes of `place` is one to the storage the
    /// place designates, and one that may be written through only if the
    /// reference the place goes through may.
    fn verify_reference(&self, make: RefMakeOp, place: &Place) -> Result<()> {
        let result = make.get_result(self.ctx).get_type(self.ctx);
        let result = export_type(self.ctx, self.params, result)?;
        let Some(made) = reference_capability(&result) else {
            return Ok(());
        };
        let designated = if place.steps.is_empty() {
            self.slots[place.slot].designated()
        } else {
            &place.ty
        };
        let op = make.get_operation();
        if !types_compatible(made.target, designated) {
            return self.refuse(
                op,
                &format!("makes a {result} of a place holding a {designated}"),
            );
        }
        if self
            .permission(place)
            .is_some_and(|permission| !permission.satisfies(&made.permission))
        {
            return self.refuse(
                op,
                &format!("makes a {result} of a place it may not write through"),
            );
        }
        Ok(())
    }

    /// The permission `place` is reached with: that of the reference its
    /// root binds, or of the last pointer it steps through; `None` for
    /// storage reached through neither.
    fn permission(&self, place: &Place) -> Option<ReferencePermission> {
        let root = &self.slots[place.slot];
        let bound = reference_capability(&root.ty)
            .filter(|_| root.ref_binding)
            .map(|capability| capability.permission);
        std::iter::once(root.designated())
            .chain(place.steps.iter().map(|(_, ty)| ty))
            .zip(&place.steps)
            .filter(|(_, (subscripts, _))| *subscripts)
            .filter_map(|(base, _)| reference_capability(base))
            .last()
            .map_or(bound, |pointer| Some(pointer.permission))
    }

    /// Each loan of `op` records its place as a `mojito.place` does, and a
    /// mutable one is of a place that may be written through. The
    /// reference a loan's place goes through refers to storage on the
    /// place's path; which of its steps is not recorded.
    fn verify_loans(&self, op: LoansEstablishOp) -> Result<()> {
        let operation = op.get_operation();
        let Some(loans) = op.loans(self.ctx) else {
            return Ok(());
        };
        let operands = LoanOperands::of(self.ctx, operation, loans.loans.len());
        for (loan, reference) in loans.loans.iter().zip(operands.places) {
            let recorded = PlaceAttr {
                root_ty: loan.root_ty.clone(),
                ty: loan.ty.clone(),
                through: loan.through.clone(),
            };
            let place = self.place(operation, reference, &recorded)?;
            let through = place.through.and_then(|slot| self.capability(slot));
            let permission = through.as_ref().map_or_else(
                || self.permission(&place),
                |capability| Some(capability.permission.clone()),
            );
            if loan.mutable
                && permission
                    .is_some_and(|permission| !permission.satisfies(&ReferencePermission::Mutable))
            {
                return self.refuse(
                    operation,
                    "lends mutably a place its reference may not write through",
                );
            }
            let Some(through) = through else {
                continue;
            };
            let designates = std::iter::once(self.slots[place.slot].designated())
                .chain(place.steps.iter().flat_map(|(_, ty)| {
                    std::iter::once(ty)
                        .chain(reference_record(ty).map(|reference| &reference.referent))
                }))
                .any(|storage| types_compatible(through.target, storage));
            if !designates {
                return self.refuse(
                    operation,
                    &format!(
                        "lends a place through a reference to {}, which is not on its path",
                        through.target
                    ),
                );
            }
        }
        Ok(())
    }

    /// The reference the slot `slot` holds: a `ref` binding's, or a
    /// pointer's. A `mut` or `ref` parameter's slot is the caller's
    /// storage, so a pointer in it is a value.
    fn capability(&self, slot: usize) -> Option<ReferenceCapability<'_>> {
        let held = &self.slots[slot];
        (held.ref_binding || !self.signature.is_ref(slot))
            .then(|| reference_capability(&held.ty))
            .flatten()
    }

    /// The place `reference`, an operand of `op`, reaches, which `op`
    /// records as `recorded`: its root's type is the slot's, its own is its
    /// last step's, and what it goes through is a slot holding a reference.
    fn place(&self, op: Ptr<Operation>, reference: Value, recorded: &PlaceAttr) -> Result<Place> {
        let ctx = self.ctx;
        let slot_of = |value: Value| self.slots.iter().position(|slot| slot.value == value);
        let Some(slot) = slot_of(place_root(ctx, reference)) else {
            return self.refuse(op, "names a place no steps lead to from a slot");
        };
        let mut steps = Vec::new();
        let mut at = reference;
        while let Some(step) = at.defining_op().filter(|step| is_place_step(ctx, *step)) {
            let subscripts = Operation::get_op::<RefProjectOp>(step, ctx)
                .and_then(|project| project.step(ctx))
                .is_some_and(|project| matches!(project, PayloadProject::Index));
            steps.push((subscripts, referent_type(ctx, self.params, at)?));
            at = step.deref(ctx).get_operand(0);
        }
        steps.reverse();
        let (OptionalType::Some(root_ty), OptionalType::Some(ty)) =
            (&recorded.root_ty, &recorded.ty)
        else {
            return self.refuse(op, "names a place without its types");
        };
        let root_ty = export_type(ctx, self.params, *root_ty)?;
        let ty = export_type(ctx, self.params, *ty)?;
        let root = &self.slots[slot];
        if root_ty != root.ty {
            return self.refuse(
                op,
                &format!(
                    "types the root of its place a {root_ty}, but its slot `{}` holds a {}",
                    root.name, root.ty
                ),
            );
        }
        let last = steps.last().map_or_else(|| root.designated(), |(_, ty)| ty);
        if ty != *last && !(steps.is_empty() && ty == root.ty) {
            return self.refuse(
                op,
                &format!("types its place a {ty}, but it reaches a {last}"),
            );
        }
        let through = match recorded.through {
            OptionalNumber::Some(slot) => Some(self.through(op, slot as usize)?),
            OptionalNumber::Absent => None,
        };
        Ok(Place {
            slot,
            steps,
            ty,
            through,
        })
    }

    /// The slot `slot` a place of `op` goes through, which holds a
    /// reference: a `mut` or `ref` parameter's, a `ref` binding's, or a
    /// pointer's to storage a loan tracks.
    fn through(&self, op: Ptr<Operation>, slot: usize) -> Result<usize> {
        let Some(held) = self.slots.get(slot) else {
            return self.refuse(
                op,
                &format!(
                    "goes through slot {slot}, but its function has {}",
                    self.slots.len()
                ),
            );
        };
        let refers = held.ref_binding
            || self.signature.is_ref(slot)
            || held
                .ty
                .pointer_lit_ref()
                .is_some_and(|reference| reference.origin.pointer_loan_origin().is_some());
        if refers {
            Ok(slot)
        } else {
            self.refuse(
                op,
                &format!(
                    "goes through its slot `{}`, which holds a {}, no reference",
                    held.name, held.ty
                ),
            )
        }
    }

    fn refuse<T>(&self, op: Ptr<Operation>, finding: &str) -> Result<T> {
        refuse(self.ctx, op, finding)
    }
}

/// The reference `op`, which carries a `mojito.place`, reaches it by: what
/// a store writes through, or any other's first operand.
fn accessed(ctx: &Context, op: Ptr<Operation>) -> Value {
    let position = usize::from(Operation::is_op::<crate::lit::var::RefStoreOp>(op, ctx));
    op.deref(ctx).get_operand(position)
}
