//! What a lifecycle op is held to.
//!
//! What a pointer load says of itself is its own verifier's
//! ([`verify_consumed`]). Which member a site runs is its type's
//! declaration's, so naming it is a symbol use's to judge
//! ([`verify_member_use`]), as upstream's `FuncSymbolAttr::verifySymbolUses`
//! judges the member that destructor and copy insertion call.
//!
//! Types are compared by [`types_compatible`], where upstream's are equal.

use pliron::context::{Context, Ptr};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_checked::declarations::Declarations;
use mojito_types::origin::Mutability;
use mojito_types::types::{Ty, TyKind, is_symbolic};

use super::{DestroyOp, DropRegOp, PointerDestroyOp, ValueCopyOp, ValueMoveOp, destructor};
use crate::hlcf::interfaces::op_name;
use crate::kgen::call::{CallParamOp, FuncSymbolAttr, RaiseEdgeInterface};
use crate::kgen::memory::{GepIndex, gep_index};
use crate::kgen::ops::FuncOp;
use crate::kgen::pog::OptionalType;
use crate::kgen::types::VariantType;
use crate::kgen::variant::VariantCreateOp;
use crate::lifecycle_rules::use_constructor_member;
use crate::mojito::call::{CallMethodOp, PayloadResultAdapter, name_of};
use crate::mojito::slot::{ATTR_KEY_MOJITO_VAR_USE, VarUseAttr, referent};
use crate::mojito::variant::{VariantCopyOp, constructor};
use crate::transforms::callees::{called_function, passed_deinit_receiver};
use crate::type_facts::{reference_record, types_compatible};
use crate::types::{ExportContext, dyn_cast, export_type};

/// The lifecycle op `op` names the member the declaration of its value's
/// type records, and none where it records none, and one ending a value of a
/// memory-only type ends it in its storage.
pub fn verify_member_use(
    ctx: &Context,
    params: &ExportContext,
    declarations: &Declarations,
    op: Ptr<Operation>,
) -> Result<()> {
    verify_deinit_receiver(ctx, params, declarations, op)?;
    let Some(MemberUse { ty, member, named }) = MemberUse::of(ctx, op) else {
        return Ok(());
    };
    let Some(ty) = ty else {
        return Ok(());
    };
    let ty = export_type(ctx, params, ty)?;
    if Operation::is_op::<DropRegOp>(op, ctx) && !declarations.register_passable(&ty) {
        return verify_err!(
            op.deref(ctx).loc(),
            "`{}` destroys a value of memory-only type {ty}, which dies in its storage",
            op_name(ctx, op)
        );
    }
    let spelled =
        |name: Option<&str>| name.map_or_else(|| "none".to_string(), |name| format!("`{name}`"));
    let found = spelled(named.as_deref());
    let refuse =
        |finding: String| verify_err!(op.deref(ctx).loc(), "`{}` {finding}", op_name(ctx, op));
    let Some(member) = member else {
        return if named.is_none() {
            Ok(())
        } else {
            refuse(format!("borrows a {ty}, but names the member {found}"))
        };
    };
    let recorded = declarations.struct_member(&ty, member);
    if recorded != named.as_deref() {
        return refuse(format!(
            "of a {ty} names {found}, but its {member} is {}",
            spelled(recorded)
        ));
    }
    if member == "__copyinit__"
        && named.is_none()
        && in_an_instance(ctx, op)
        && !is_symbolic(&ty)
        && !declarations.copy_runs_no_code(&ty)
    {
        return refuse(format!(
            "of a {ty} names no constructor, but the copy runs code"
        ));
    }
    if recorded.is_some_and(|symbol| declarations.function(symbol).is_none()) {
        return refuse(format!(
            "of a {ty} names {found}, which neither the module nor a package it links defines"
        ));
    }
    Ok(())
}

/// The pointer load `op` of an `element` takes a pointer to one that may be
/// written, and an `Int`, and yields the element. A destroy also takes a
/// reference, the address a handle's assignment has, and yields `None`.
pub(super) fn verify_consumed(
    ctx: &Context,
    op: Ptr<Operation>,
    element: TypeHandle,
) -> Result<()> {
    let destroys = Operation::is_op::<PointerDestroyOp>(op, ctx);
    let params = ExportContext::default();
    let ty = |value: Value| export_type(ctx, &params, value.get_type(ctx));
    let (pointer, index, result) = {
        let op = op.deref(ctx);
        (op.get_operand(0), op.get_operand(1), op.get_result(0))
    };
    let (pointer, index, result) = (ty(pointer)?, ty(index)?, ty(result)?);
    let element = export_type(ctx, &params, element)?;
    let refuse =
        |finding: String| verify_err!(op.deref(ctx).loc(), "`{}` {finding}", op_name(ctx, op));
    let addressed = pointer
        .pointer_lit_ref()
        .or_else(|| reference_record(&pointer).filter(|_| destroys).cloned());
    let addresses = addressed.is_some_and(|reference| {
        reference.mutability != Mutability::Immutable
            && types_compatible(&reference.referent, &element)
    });
    if !addresses {
        return refuse(format!(
            "takes a mutable pointer to a {element}, not a {pointer}"
        ));
    }
    if index != Ty::int() {
        return refuse(format!("reads at a {index}, not an Int"));
    }
    let yielded = if destroys { Ty::none() } else { element };
    if types_compatible(&result, &yielded) {
        Ok(())
    } else {
        refuse(format!("yields a {result}, not a {yielded}"))
    }
}

/// A `deinit` receiver `op` passes by value is register-passable: a
/// memory-only one is upstream's `DeinitMem`, which takes its address.
fn verify_deinit_receiver(
    ctx: &Context,
    params: &ExportContext,
    declarations: &Declarations,
    op: Ptr<Operation>,
) -> Result<()> {
    let callee = called_function(ctx, op);
    let declaration = callee.and_then(|symbol| declarations.function(&symbol));
    let Some(receiver) = passed_deinit_receiver(ctx, op, declaration) else {
        return Ok(());
    };
    let ty = export_type(ctx, params, receiver.get_type(ctx))?;
    let addressed = matches!(ty.kind(), TyKind::Ref(_) | TyKind::KgenPointer { .. })
        || reference_record(&ty).is_some();
    if addressed || declarations.register_passable(&ty) {
        return Ok(());
    }
    verify_err!(
        op.deref(ctx).loc(),
        "`{}` ends its receiver in its storage, but is passed a {ty} by value",
        op_name(ctx, op)
    )
}

/// What an op says of the lifecycle member it runs.
struct MemberUse {
    /// The type whose member it is; `None` where only an instance knows it.
    ty: Option<TypeHandle>,
    /// The member's name; `None` for a use that runs none.
    member: Option<&'static str>,
    /// The symbol the op names it by.
    named: Option<String>,
}

impl MemberUse {
    fn of(ctx: &Context, op: Ptr<Operation>) -> Option<Self> {
        let operand = || op.deref(ctx).get_operand(0).get_type(ctx);
        let result = || op.deref(ctx).get_result(0).get_type(ctx);
        let symbol = |member: Option<FuncSymbolAttr>| member.map(|member| member.symbol);
        let made = |ty, member, named| {
            Some(Self {
                ty,
                member: Some(member),
                named,
            })
        };
        let copied = |adapter: &PayloadResultAdapter, value: Option<Value>| match adapter {
            PayloadResultAdapter::Absent => None,
            PayloadResultAdapter::CopyIteratorReference(name) => made(
                value.map(|value| value.get_type(ctx)),
                "__copyinit__",
                name_of(name),
            ),
        };
        if Operation::is_op::<ValueCopyOp>(op, ctx) {
            made(Some(result()), "__copyinit__", symbol(constructor(ctx, op)))
        } else if Operation::is_op::<ValueMoveOp>(op, ctx) {
            made(Some(result()), "__moveinit__", symbol(constructor(ctx, op)))
        } else if Operation::is_op::<DropRegOp>(op, ctx) {
            made(Some(operand()), "__deinit__", symbol(destructor(ctx, op)))
        } else if let Some(destroy) = Operation::get_op::<DestroyOp>(op, ctx) {
            let ty = match destroy.place(ctx) {
                Some(place) => match place.ty {
                    OptionalType::Some(ty) => Some(ty),
                    OptionalType::Absent => None,
                },
                None => referent(ctx, operand()),
            };
            made(ty, "__deinit__", symbol(destructor(ctx, op)))
        } else if let Some(destroy) = Operation::get_op::<PointerDestroyOp>(op, ctx) {
            made(
                destroy.element(ctx),
                "__deinit__",
                symbol(destructor(ctx, op)),
            )
        } else if Operation::is_op::<VariantCreateOp>(op, ctx) {
            made(
                payload(ctx, op, result()),
                "__moveinit__",
                symbol(constructor(ctx, op)),
            )
        } else if Operation::is_op::<VariantCopyOp>(op, ctx) {
            made(
                payload(ctx, op, operand()),
                "__copyinit__",
                symbol(constructor(ctx, op)),
            )
        } else if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
            copied(&call.gap(ctx)?.result_adapter, call.value_result(ctx))
        } else if let Some(call) = Operation::get_op::<CallParamOp>(op, ctx) {
            copied(&call.gap(ctx)?.result_adapter, call.value_result(ctx))
        } else {
            let using = op
                .deref(ctx)
                .attributes
                .get::<VarUseAttr>(&ATTR_KEY_MOJITO_VAR_USE)
                .cloned()?;
            Some(Self {
                ty: referent(ctx, operand()),
                member: use_constructor_member(using.mode.export()),
                named: name_of(&using.constructor),
            })
        }
    }
}

/// The type of the alternative of `variant` that `op` selects, when its
/// index is known.
fn payload(ctx: &Context, op: Ptr<Operation>, variant: TypeHandle) -> Option<TypeHandle> {
    let GepIndex::Known(index) = gep_index(ctx, op)? else {
        return None;
    };
    dyn_cast::<VariantType>(ctx, variant)?
        .0
        .get(usize::try_from(index).ok()?)
        .copied()
}

/// Whether `op` is beneath a `kgen.func`, where a copy that runs code names
/// its constructor: a generator's may await the instance that knows it.
fn in_an_instance(ctx: &Context, op: Ptr<Operation>) -> bool {
    std::iter::successors(Some(op), |op| op.deref(ctx).get_parent_op(ctx))
        .any(|op| Operation::is_op::<FuncOp>(op, ctx))
}
