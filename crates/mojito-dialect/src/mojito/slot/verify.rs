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
use mojito_types::param_expr::domain::IntDomain;

use super::{
    ATTR_KEY_MOJITO_SLOTS, PayloadIntrinsic, PayloadProject, PlaceAttr, RefMakeOp, RefProjectOp,
    SlotsAttr, StorageGetOp, VarStoreAttr, carried_place, is_place_step, is_slot, place_root,
    referent,
};
use crate::export::{Packages, export_declarations, slot_values};
use crate::hlcf::interfaces::op_name;
use crate::kgen::call::{CallIndirectOp, CallOp, CallParamOp};
use crate::kgen::memory::{GepIndex, gep_index};
use crate::kgen::ops::{FuncOp, GeneratorOp, Signature as OpSignature};
use crate::kgen::param::domain::{declared_struct, int_domain, spelled_type};
use crate::kgen::param::order::same_type;
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::kgen::types::{ParamType, ParamTypeBody, StructType, VariantType};
use crate::lit::ops::TryOp;
use crate::lit::origin::holds_loan;
use crate::lit::types::RefType;
use crate::lit::var::{GerElement, RefStructGerOp, VarDeclOp};
use crate::mojito::call::CallMethodOp;
use crate::mojito::lifecycle::verify::verify_member_use;
use crate::mojito::lifecycle::{DestroyOp, DropRegOp};
use crate::mojito::loan::{LoanOperands, LoansEstablishOp};
use crate::mojito::{ATTR_KEY_MOJITO_BODY, BodyAttr, PayloadErrorSlot};
use crate::pop::memory::pointer_struct;
use crate::pop::types::{ArraySizeSlot, ArrayType};
use crate::type_facts::{
    ReferenceCapability, ReferencePermission, contains_runtime_pack, indexed_place_element_types,
    reference_capability, storage_element_types, types_compatible,
};
use crate::types::{ExportContext, dyn_cast, export_type, import_type, isa};

/// A `lit.ref_struct_ger` to an element by its index steps off storage
/// that has it, to the element's type. One at a parameter index, whose
/// field and type only an instance knows, steps off a struct, or a type
/// parameter standing for one. A field by its name is its struct's
/// declaration's to judge ([`verify_place_uses`]).
pub fn verify_element_step(ctx: &Context, op: RefStructGerOp, element: &GerElement) -> Result<()> {
    let GerElement::Index(index) = element else {
        return Ok(());
    };
    let step = Step::of(ctx, op.get_operation());
    let base = step.base;
    let spelled = || spelled_type(ctx, base);
    let GepIndex::Known(index) = index else {
        let parameter = dyn_cast::<ParamType>(ctx, base)
            .is_some_and(|held| !matches!(held.0, ParamTypeBody::Assoc { .. }));
        let selects = parameter || declared_struct(ctx, base).is_some();
        return if selects {
            Ok(())
        } else {
            step.refuse(&format!(
                "selects a field at a parameter index of a {}, no struct or type parameter",
                spelled()
            ))
        };
    };
    let index = usize::try_from(*index).unwrap_or(usize::MAX);
    let tuple = dyn_cast::<StructType>(ctx, base).map(|held| held.0.clone());
    let (declared, count) = if let Some(elements) = tuple {
        (elements.get(index).copied(), Some(elements.len()))
    } else if let Some(array) = dyn_cast::<ArrayType>(ctx, base) {
        let count = match array.size {
            ArraySizeSlot::Known(size) => usize::try_from(size).ok(),
            ArraySizeSlot::Expr(_) => None,
        };
        let held = count.is_none_or(|count| index < count);
        (held.then_some(array.element), count)
    } else {
        return step.refuse(&format!(
            "selects element {index} of a {}, no tuple or array",
            spelled()
        ));
    };
    match declared {
        None => step.refuse(&format!(
            "selects element {index} of a {}, which has {}",
            spelled(),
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
    let held = match loaded {
        Loaded::Place => designated_type(ctx, reference),
        Loaded::Slot | Loaded::Referent => referent_type(ctx, reference),
    };
    let result = op.deref(ctx).get_result(0).get_type(ctx);
    let holds = match loaded {
        Loaded::Referent => same_type(ctx, result, held),
        Loaded::Slot | Loaded::Place => types_compatible(ctx, result, held),
    };
    if holds {
        Ok(())
    } else {
        refuse(
            ctx,
            op,
            &format!(
                "reads a {} through a reference to {}",
                spelled_type(ctx, result),
                spelled_type(ctx, held)
            ),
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
    let found = value.get_type(ctx);
    let spelled = |ty| spelled_type(ctx, ty);
    let into = |held| {
        let (found, held) = (spelled(found), spelled(held));
        refuse(
            ctx,
            op,
            &format!("writes a {found} through a reference to {held}"),
        )
    };
    match stored {
        Stored::Place => {
            let held = designated_type(ctx, reference);
            // Storage of a reference type takes a reference, or a value
            // written through the one it holds.
            let written = types_compatible(ctx, found, held)
                || referent(ctx, held).is_some_and(|inner| types_compatible(ctx, found, inner));
            if written { Ok(()) } else { into(held) }
        }
        Stored::Referent => {
            let ty = reference.get_type(ctx);
            let Some(capability) = reference_capability(ctx, ty) else {
                return Ok(());
            };
            if !capability.permission.allows_write() {
                return refuse(
                    ctx,
                    op,
                    &format!("writes through a {}, which is immutable", spelled(ty)),
                );
            }
            if types_compatible(ctx, found, capability.target) {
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
                let slot = referent_type(ctx, reference);
                if !types_compatible(ctx, found, *binding) {
                    let (found, binding) = (spelled(found), spelled(*binding));
                    return refuse(ctx, op, &format!("binds a {found} as a {binding}"));
                }
                if !types_compatible(ctx, *binding, slot) {
                    let (binding, slot) = (spelled(*binding), spelled(slot));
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
    let slot = decl.get_result(ctx);
    if !binds_reference(ctx, slot) {
        return Ok(());
    }
    let held = referent_type(ctx, slot);
    if isa::<RefType>(ctx, held) {
        Ok(())
    } else {
        refuse(
            ctx,
            decl.get_operation(),
            &format!("binds a reference, but holds a {}", spelled_type(ctx, held)),
        )
    }
}

/// Check each place a body of `module` names, and each value it types,
/// against the function's slots and the declarations of the module and of
/// the package it links, resolved through `packages`.
///
/// They say which field a step names and its type at its struct's
/// arguments, what a `mojito.place` and a `mojito.loans` record of their
/// places, what a `mojito.ref_make` may refer to and whether it may be
/// written through, which member a copy, a move, or a death runs
/// ([`verify_member_use`]), that an error slot named by its number is one
/// the body keeps, and that no `RuntimePack` leaves a signature.
pub fn verify_place_uses(ctx: &Context, module: ModuleOp, packages: Packages<'_>) -> Result<()> {
    let params = &ExportContext::default();
    let declarations = &export_declarations(ctx, params, module, packages)?;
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
            slots: body_slots(ctx, op, entry, &symbol)?,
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
    let spelled = |ty| spelled_type(ctx, ty);
    match project {
        PayloadProject::Rebind => Ok(()),
        PayloadProject::Index => {
            let step = Step::of(ctx, operation);
            let index = operation.deref(ctx).get_operand(1).get_type(ctx);
            if int_domain(ctx, index) != Some(IntDomain::Int) {
                return step.refuse(&format!("subscripts by a {}, not an Int", spelled(index)));
            }
            let Some(elements) = indexed_place_element_types(ctx, step.base) else {
                return step.refuse(&format!(
                    "subscripts a {}, which no step indexes",
                    spelled(step.base)
                ));
            };
            // An empty pack's instance keeps no element type: its every
            // index is out of range.
            if elements.is_empty() || selects(ctx, step.result, &elements) {
                Ok(())
            } else {
                step.refuse(&format!(
                    "refers to a {}, no element of a {}",
                    spelled(step.result),
                    spelled(step.base)
                ))
            }
        }
        PayloadProject::Variant => {
            let step = Step::of(ctx, operation);
            let Some(variant) = dyn_cast::<VariantType>(ctx, step.base) else {
                return step.refuse(&format!(
                    "selects an alternative of a {}, no variant",
                    spelled(step.base)
                ));
            };
            let Some(GepIndex::Known(index)) = gep_index(ctx, operation) else {
                return Ok(());
            };
            let declared = usize::try_from(index)
                .ok()
                .and_then(|index| variant.0.get(index));
            match declared {
                None => step.refuse(&format!(
                    "selects alternative {index} of a {}, which has {}",
                    spelled(step.base),
                    variant.0.len()
                )),
                Some(declared) => step.verify_result(&format!("alternative {index}"), *declared),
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
    let operation = op.get_operation();
    let (base, index) = {
        let operation = operation.deref(ctx);
        (operation.get_operand(0), operation.get_operand(1))
    };
    let result = op.get_result(ctx).get_type(ctx);
    let (base, index) = (base.get_type(ctx), index.get_type(ctx));
    let spelled = |ty| spelled_type(ctx, ty);
    if int_domain(ctx, index) != Some(IntDomain::Int) {
        let index = spelled(index);
        return refuse(ctx, operation, &format!("reads at a {index}, not an Int"));
    }
    let Some(elements) = storage_element_types(ctx, intrinsic.export(), base) else {
        return refuse(
            ctx,
            operation,
            &format!("reads a {}, which is no {intrinsic:?}", spelled(base)),
        );
    };
    if elements.is_empty() || selects(ctx, result, &elements) {
        Ok(())
    } else {
        refuse(
            ctx,
            operation,
            &format!(
                "reads a {}, no element of a {}",
                spelled(result),
                spelled(base)
            ),
        )
    }
}

/// Whether a value of `ty` is one of `elements`, or a reference element's
/// referent.
fn selects(ctx: &Context, ty: TypeHandle, elements: &[TypeHandle]) -> bool {
    elements.iter().any(|element| {
        types_compatible(ctx, ty, *element)
            || referent(ctx, *element).is_some_and(|referent| types_compatible(ctx, ty, referent))
    })
}

/// The type of the storage the place reference `reference` designates,
/// which the next step applies to: its referent, or, of the slot of a
/// `ref` binding, the referent of the reference the slot holds.
fn designated_type(ctx: &Context, reference: Value) -> TypeHandle {
    let held = referent_type(ctx, reference);
    referent(ctx, held)
        .filter(|_| binds_reference(ctx, reference))
        .unwrap_or(held)
}

/// The type `reference`, a `!lit.ref`, refers to.
fn referent_type(ctx: &Context, reference: Value) -> TypeHandle {
    let ty = reference.get_type(ctx);
    referent(ctx, ty).unwrap_or(ty)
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
    let slots = slot_values(ctx, entry, &kept, symbol)?;
    Ok(slots
        .into_iter()
        .map(|(value, var)| Slot {
            value,
            ty: referent_type(ctx, value),
            ref_binding: var.ref_binding,
            name: var.name,
        })
        .collect())
}

/// A place's step: the storage it is off, and what it refers to.
struct Step<'a> {
    ctx: &'a Context,
    op: Ptr<Operation>,
    base: TypeHandle,
    result: TypeHandle,
}

impl<'a> Step<'a> {
    fn of(ctx: &'a Context, op: Ptr<Operation>) -> Self {
        let (base, result) = {
            let operation = op.deref(ctx);
            (operation.get_operand(0), operation.get_result(0))
        };
        Self {
            ctx,
            op,
            base: designated_type(ctx, base),
            result: referent_type(ctx, result),
        }
    }

    /// The step refers to a value of the type `declared` of the `selected`
    /// part of its base.
    fn verify_result(&self, selected: &str, declared: TypeHandle) -> Result<()> {
        if types_compatible(self.ctx, self.result, declared) {
            Ok(())
        } else {
            let spelled = |ty| spelled_type(self.ctx, ty);
            self.refuse(&format!(
                "refers to a {}, but {selected} of its {} is a {}",
                spelled(self.result),
                spelled(self.base),
                spelled(declared)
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
    ty: TypeHandle,
    ref_binding: bool,
}

impl Slot {
    /// The type of the storage the whole slot designates
    /// ([`designated_type`]).
    fn designated(&self, ctx: &Context) -> TypeHandle {
        referent(ctx, self.ty)
            .filter(|_| self.ref_binding)
            .unwrap_or(self.ty)
    }
}

/// A place as an op records it, its root found by its steps.
struct Place {
    slot: usize,
    /// Each step's referent, and whether it subscripts.
    steps: Vec<(bool, TypeHandle)>,
    ty: TypeHandle,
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
            let spelled = || spelled_type(self.ctx, slot.ty);
            if slot.ref_binding && !isa::<RefType>(self.ctx, slot.ty) {
                return refuse(
                    self.ctx,
                    function,
                    &format!(
                        "binds a reference to its slot `{}`, which holds a {}",
                        slot.name,
                        spelled()
                    ),
                );
            }
            if contains_runtime_pack(self.ctx, slot.ty) {
                return refuse(
                    self.ctx,
                    function,
                    &format!(
                        "holds a {} in its slot `{}`, a type only a signature has",
                        spelled(),
                        slot.name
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
                let holds = contains_runtime_pack(self.ctx, handle);
                packs.insert(handle, holds);
                holds
            };
            if holds {
                let ty = spelled_type(self.ctx, handle);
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
        let step = Step::of(self.ctx, op);
        let base = &export_type(self.ctx, self.params, step.base)?;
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
            Some((_, declared)) => {
                let declared = import_type(self.ctx, declared)?;
                step.verify_result(&format!("field `{field}`"), declared)
            }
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
        let Some(made) = reference_capability(self.ctx, result) else {
            return Ok(());
        };
        let designated = if place.steps.is_empty() {
            self.slots[place.slot].designated(self.ctx)
        } else {
            place.ty
        };
        let op = make.get_operation();
        let spelled = |ty| spelled_type(self.ctx, ty);
        if !types_compatible(self.ctx, made.target, designated) {
            let (result, designated) = (spelled(result), spelled(designated));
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
                &format!(
                    "makes a {} of a place it may not write through",
                    spelled(result)
                ),
            );
        }
        Ok(())
    }

    /// The permission `place` is reached with: that of the reference its
    /// root binds, or of the last pointer it steps through; `None` for
    /// storage reached through neither.
    fn permission(&self, place: &Place) -> Option<ReferencePermission> {
        let root = &self.slots[place.slot];
        let bound = reference_capability(self.ctx, root.ty)
            .filter(|_| root.ref_binding)
            .map(|capability| capability.permission);
        std::iter::once(root.designated(self.ctx))
            .chain(place.steps.iter().map(|(_, ty)| *ty))
            .zip(&place.steps)
            .filter(|(_, (subscripts, _))| *subscripts)
            .filter_map(|(base, _)| reference_capability(self.ctx, base))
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
            let designates = std::iter::once(self.slots[place.slot].designated(self.ctx))
                .chain(
                    place
                        .steps
                        .iter()
                        .flat_map(|(_, ty)| std::iter::once(*ty).chain(referent(self.ctx, *ty))),
                )
                .any(|storage| types_compatible(self.ctx, through.target, storage));
            if !designates {
                return self.refuse(
                    operation,
                    &format!(
                        "lends a place through a reference to {}, which is not on its path",
                        spelled_type(self.ctx, through.target)
                    ),
                );
            }
        }
        Ok(())
    }

    /// The reference the slot `slot` holds: a `ref` binding's, or a
    /// pointer's. A `mut` or `ref` parameter's slot is the caller's
    /// storage, so a pointer in it is a value.
    fn capability(&self, slot: usize) -> Option<ReferenceCapability> {
        let held = &self.slots[slot];
        (held.ref_binding || !self.signature.is_ref(slot))
            .then(|| reference_capability(self.ctx, held.ty))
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
            steps.push((subscripts, referent_type(ctx, at)));
            at = step.deref(ctx).get_operand(0);
        }
        steps.reverse();
        let (OptionalType::Some(root_ty), OptionalType::Some(ty)) =
            (&recorded.root_ty, &recorded.ty)
        else {
            return self.refuse(op, "names a place without its types");
        };
        let (root_ty, ty) = (*root_ty, *ty);
        let spelled = |ty| spelled_type(ctx, ty);
        let root = &self.slots[slot];
        if !same_type(ctx, root_ty, root.ty) {
            return self.refuse(
                op,
                &format!(
                    "types the root of its place a {}, but its slot `{}` holds a {}",
                    spelled(root_ty),
                    root.name,
                    spelled(root.ty)
                ),
            );
        }
        let last = steps
            .last()
            .map_or_else(|| root.designated(ctx), |(_, ty)| *ty);
        if !(same_type(ctx, ty, last) || steps.is_empty() && same_type(ctx, ty, root.ty)) {
            let (ty, last) = (spelled(ty), spelled(last));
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
            || pointer_struct(self.ctx, held.ty)
                .and_then(|pointer| pointer.reference(self.ctx))
                .is_some_and(|reference| holds_loan(self.ctx, reference.origin.origin));
        if refers {
            Ok(slot)
        } else {
            self.refuse(
                op,
                &format!(
                    "goes through its slot `{}`, which holds a {}, no reference",
                    held.name,
                    spelled_type(self.ctx, held.ty)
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
