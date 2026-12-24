//! Gaps of MIR's variable slots and places, which a body keeps until
//! `lower-memory` lowers them.
//!
//! A body keeping its slots holds one upstream `lit.var.decl` per slot
//! that is no parameter, at the head of its entry block, and binds each
//! parameter slot as an entry-block argument ([`crate::lit::var`]). MIR's
//! slot table is the function's, where upstream's `lit.var.decl` sits at
//! the declaration. What upstream does not hold:
//!
//! - `mojito.slots` ([`SlotsAttr`]): a generator's parameter slots, whose
//!   presence says the body keeps its slots;
//! - `mojito.var` ([`VarAttr`]): a `lit.var.decl`'s source name and
//!   whether it binds a reference;
//! - `mojito.var_declare` ([`VarDeclareOp`]): MIR's `var.declare`, where a
//!   `var x: T` slot's scope begins, which upstream's `lit.var.decl` marks
//!   by where it sits;
//! - `mojito.var_use` and `mojito.var_store` ([`VarUseAttr`],
//!   [`VarStoreAttr`]): what MIR's `var.use` and `var.store` carry beyond
//!   the `lit` access op standing for each;
//! - `mojito.place` ([`PlaceAttr`]): what MIR's place keeps beyond the
//!   steps leading to it: its root's and its own checked types, and the
//!   reference it is accessed through;
//! - `mojito.ref_make` ([`RefMakeOp`]): MIR's `ref.make`, a place's
//!   reference retyped as the reference the checker made of it. Upstream's
//!   reference to a place is the place's own reference, or its
//!   `lit.ref.immut` or `lit.ref.upcast`, typed from the variable's own
//!   origin, where MIR's slot carries none;
//! - `mojito.ref_project` ([`RefProjectOp`]): a place's subscript, variant
//!   payload, or rebind step, where upstream addresses storage by a
//!   `pop.variadic.get`, a `pop.variant.bitcast`, or a `kgen.rebind` of a
//!   pointer;
//! - `mojito.storage_get` ([`StorageGetOp`]): MIR's `index.get` of
//!   compiler-private storage ([`IntrinsicAttr`]), which upstream reads by
//!   a `kgen.struct.extract` or a `pop.variadic.get`;
//! - `mojito.tuple_make` ([`TupleMakeAttr`]): a `kgen.struct_create` that
//!   is MIR's `tuple.make`, which moves its elements into the storage.

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface, OneResultInterface,
};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, format, op_interface_impl,
    pliron_attr, pliron_op,
};
use pliron::identifier::Identifier;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_ir::{MirIntrinsicSubscript, UseMode};
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind};

use crate::effects::MemoryEffectsInterface;
use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::new_op;
use crate::kgen::memory::{GepIndex, gep_index, set_gep_index};
use crate::kgen::ops::GeneratorOp;
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::lit::types::RefType;
use crate::lit::var::{RefStructGerOp, VarDeclOp};
use crate::mojito::OptionalName;
use crate::types::{import_type, read};

pliron::dict_key!(
    /// The key of a `kgen.generator`'s [`SlotsAttr`].
    ATTR_KEY_MOJITO_SLOTS,
    "mojito_slots"
);
pliron::dict_key!(
    /// The key of a `lit.var.decl`'s [`VarAttr`].
    ATTR_KEY_MOJITO_VAR,
    "mojito_var"
);
pliron::dict_key!(
    /// The key of a `lit` access op's [`VarUseAttr`].
    ATTR_KEY_MOJITO_VAR_USE,
    "mojito_var_use"
);
pliron::dict_key!(
    /// The key of a `lit.ref.store`'s [`VarStoreAttr`].
    ATTR_KEY_MOJITO_VAR_STORE,
    "mojito_var_store"
);
pliron::dict_key!(
    /// The key of a `lit` access op's [`PlaceAttr`].
    ATTR_KEY_MOJITO_PLACE,
    "mojito_place"
);
pliron::dict_key!(
    /// The key of a `mojito.ref_project`'s [`ProjectAttr`].
    ATTR_KEY_MOJITO_PROJECT,
    "mojito_project"
);
pliron::dict_key!(
    /// The key of a `kgen.struct_create`'s [`TupleMakeAttr`].
    ATTR_KEY_MOJITO_TUPLE_MAKE,
    "mojito_tuple_make"
);
pliron::dict_key!(
    /// The key of a `mojito.storage_get`'s [`IntrinsicAttr`].
    ATTR_KEY_MOJITO_INTRINSIC,
    "mojito_intrinsic"
);

/// A slot's source name, a synthetic `$…` one for a compiler temporary,
/// and whether it binds a reference (a `ref` parameter or local).
#[format("`<` $name `, ` $ref_binding `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadVar {
    pub name: String,
    pub ref_binding: bool,
}

/// `mojito.slots<[…]>`: a body's parameter slots, in order, which its
/// entry block binds; present exactly when the body keeps its slots.
#[pliron_attr(
    name = "mojito.slots",
    format = "`<[` vec($0, CharSpace(`,`)) `]>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct SlotsAttr(pub Vec<PayloadVar>);

/// `mojito.var<name, ref_binding>`: what a `lit.var.decl` keeps of its
/// slot beyond its type.
#[pliron_attr(name = "mojito.var", format = "$0", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct VarAttr(pub PayloadVar);

/// How a `var.use` uses its slot ([`UseMode`]).
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadUseMode {
    Copy,
    Move,
    BorrowShared,
    BorrowMut,
    Forward,
}

impl PayloadUseMode {
    pub const fn import(mode: UseMode) -> Self {
        match mode {
            UseMode::Copy => Self::Copy,
            UseMode::Move => Self::Move,
            UseMode::BorrowShared => Self::BorrowShared,
            UseMode::BorrowMut => Self::BorrowMut,
            UseMode::Forward => Self::Forward,
        }
    }

    pub const fn export(self) -> UseMode {
        match self {
            Self::Copy => UseMode::Copy,
            Self::Move => UseMode::Move,
            Self::BorrowShared => UseMode::BorrowShared,
            Self::BorrowMut => UseMode::BorrowMut,
            Self::Forward => UseMode::Forward,
        }
    }
}

/// `mojito.var_use<mode, constructor>`: the `var.use` a `lit.ref.load` or
/// `lit.load.consume` of a slot is, and the `__copyinit__` or
/// `__moveinit__` it names.
#[pliron_attr(
    name = "mojito.var_use",
    format = "`<` $mode `, ` $constructor `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct VarUseAttr {
    pub mode: PayloadUseMode,
    pub constructor: OptionalName,
}

/// `mojito.var_store<binding_ty, in_place>`: the `var.store` a
/// `lit.ref.store` into a slot is, with its checked binding type and
/// whether it binds the preceding call's result storage.
#[pliron_attr(
    name = "mojito.var_store",
    format = "`<` $binding_ty `, ` $in_place `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct VarStoreAttr {
    pub binding_ty: OptionalType,
    pub in_place: bool,
}

/// `mojito.place<root_ty, ty, through>`: what a place keeps beyond its
/// steps.
///
/// Those are its root's and its own checked types, and the slot of the
/// reference it is accessed through.
#[pliron_attr(
    name = "mojito.place",
    format = "`<` $root_ty `, ` $ty `, ` $through `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct PlaceAttr {
    pub root_ty: OptionalType,
    pub ty: OptionalType,
    pub through: OptionalNumber,
}

/// The step a `mojito.ref_project` takes.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadProject {
    /// A subscript by its second operand.
    Index,
    /// An alternative's payload, its `index` attribute.
    Variant,
    /// The same storage at the result's referent.
    Rebind,
}

/// `mojito.project<step>`: a `mojito.ref_project`'s step.
#[pliron_attr(name = "mojito.project", format = "`<` $0 `>`", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ProjectAttr(pub PayloadProject);

/// `mojito.tuple_make<typed>`: a `kgen.struct_create` that is MIR's
/// `tuple.make`, and whether it named its element types.
#[pliron_attr(
    name = "mojito.tuple_make",
    format = "`<` $typed `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct TupleMakeAttr {
    pub typed: bool,
}

/// The storage a `mojito.storage_get` reads ([`MirIntrinsicSubscript`]).
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadIntrinsic {
    TupleStorage,
    VariadicStorage,
    ComptimeList,
}

impl PayloadIntrinsic {
    pub const fn import(intrinsic: MirIntrinsicSubscript) -> Self {
        match intrinsic {
            MirIntrinsicSubscript::TupleStorage => Self::TupleStorage,
            MirIntrinsicSubscript::VariadicStorage => Self::VariadicStorage,
            MirIntrinsicSubscript::ComptimeList => Self::ComptimeList,
        }
    }

    pub const fn export(self) -> MirIntrinsicSubscript {
        match self {
            Self::TupleStorage => MirIntrinsicSubscript::TupleStorage,
            Self::VariadicStorage => MirIntrinsicSubscript::VariadicStorage,
            Self::ComptimeList => MirIntrinsicSubscript::ComptimeList,
        }
    }
}

/// `mojito.intrinsic<storage>`: the storage a `mojito.storage_get` reads.
#[pliron_attr(name = "mojito.intrinsic", format = "`<` $0 `>`", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct IntrinsicAttr(pub PayloadIntrinsic);

/// `mojito.var_declare`: where the scope of its operand, a slot, begins.
#[pliron_op(
    name = "mojito.var_declare",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<0>
    ]
)]
pub struct VarDeclareOp;

impl VarDeclareOp {
    /// The declaration point of `slot`.
    pub fn new(ctx: &mut Context, slot: Value) -> Self {
        new_op(ctx, Vec::new(), vec![slot], 0)
    }
}

/// MIR's `var.declare` begins the slot's scope and touches no memory.
#[op_interface_impl]
impl MemoryEffectsInterface for VarDeclareOp {
    fn core_mnemonic(&self) -> &'static str {
        "var.declare"
    }
}

/// VD1: the op declares a slot.
impl Verify for VarDeclareOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if !is_slot(ctx, self.get_operand(ctx)) {
            return verify_err!(self.loc(ctx), "`mojito.var_declare` declares no slot");
        }
        Ok(())
    }
}

/// `mojito.ref_project`: the reference its step ([`ProjectAttr`]) takes
/// from its first operand, a reference.
#[pliron_op(
    name = "mojito.ref_project",
    format,
    interfaces = [NRegionsInterface<0>, NResultsInterface<1>, OneResultInterface]
)]
pub struct RefProjectOp;

impl RefProjectOp {
    /// The step `step` from `base`, its subscript `index` for an
    /// [`PayloadProject::Index`] step and its alternative `alternative`
    /// for a [`PayloadProject::Variant`] one, typed `result`.
    pub fn new(
        ctx: &mut Context,
        base: Value,
        step: PayloadProject,
        operand: Option<Value>,
        alternative: Option<GepIndex>,
        result: TypeHandle,
    ) -> Self {
        let operands = std::iter::once(base).chain(operand).collect();
        let op: Self = new_op(ctx, vec![result], operands, 0);
        let operation = op.get_operation();
        operation
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_PROJECT.clone(), ProjectAttr(step));
        if let Some(index) = alternative {
            set_gep_index(ctx, operation, index);
        }
        op
    }

    /// The step the op takes.
    pub fn step(&self, ctx: &Context) -> Option<PayloadProject> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<ProjectAttr>(&ATTR_KEY_MOJITO_PROJECT)
            .map(|step| step.0)
    }
}

/// RP1 to RP4: the op carries its step, projects a reference to a
/// reference, takes a subscript's index exactly when it is one, and an
/// alternative exactly when it selects one, and refers to that element or
/// alternative of its base ([`verify::verify_projected_step`]).
impl Verify for RefProjectOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation();
        let Some(step) = self.step(ctx) else {
            return verify_err!(self.loc(ctx), "`mojito.ref_project` carries its step");
        };
        verify_reference_step(ctx, op)?;
        let operands = op.deref(ctx).get_num_operands();
        let alternative = gep_index(ctx, op).is_some();
        let shaped = match step {
            PayloadProject::Index => operands == 2 && !alternative,
            PayloadProject::Variant => operands == 1 && alternative,
            PayloadProject::Rebind => operands == 1 && !alternative,
        };
        if !shaped {
            return verify_err!(
                self.loc(ctx),
                "a `mojito.ref_project` {step:?} step takes {} operands{}",
                operands,
                if alternative {
                    " and an alternative"
                } else {
                    ""
                }
            );
        }
        verify::verify_projected_step(ctx, *self, step)
    }
}

/// `mojito.ref_make`: MIR's `ref.make`, the reference its operand, a
/// place's reference (its root slot or its last step), is, typed as the
/// reference the checker made of the place.
#[pliron_op(
    name = "mojito.ref_make",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct RefMakeOp;

impl RefMakeOp {
    /// The reference `reference`, a place's reference keeping `place`,
    /// is, typed `result`.
    pub fn new(ctx: &mut Context, reference: Value, place: PlaceAttr, result: TypeHandle) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![reference], 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_PLACE.clone(), place);
        op
    }

    /// What the place keeps beyond its steps.
    pub fn place(&self, ctx: &Context) -> Option<PlaceAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<PlaceAttr>(&ATTR_KEY_MOJITO_PLACE)
            .cloned()
    }
}

/// MIR's `ref.make` reads the place it lends.
#[op_interface_impl]
impl MemoryEffectsInterface for RefMakeOp {
    fn core_mnemonic(&self) -> &'static str {
        "ref.make"
    }
}

/// RM1 to RM3: the op carries its place, retypes a place's reference, and
/// makes a reference.
impl Verify for RefMakeOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if self.place(ctx).is_none() {
            return verify_err!(
                self.loc(ctx),
                "`mojito.ref_make` carries its `mojito.place`"
            );
        }
        if !is_place_reference(ctx, self.get_operand(ctx)) {
            return verify_err!(
                self.loc(ctx),
                "`mojito.ref_make` makes a reference of a place, a slot or its step"
            );
        }
        let result = self.result_type(ctx);
        if referent(ctx, result).is_none() {
            return verify_err!(
                self.loc(ctx),
                "`mojito.ref_make` makes a reference, not a {}",
                result.disp(ctx)
            );
        }
        Ok(())
    }
}

/// `mojito.storage_get`: element `index`, its second operand, of the
/// compiler-private storage its first operand holds.
#[pliron_op(
    name = "mojito.storage_get",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<2>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct StorageGetOp;

impl StorageGetOp {
    /// Element `index` of `base`, which `intrinsic` storage holds, typed
    /// `result`.
    pub fn new(
        ctx: &mut Context,
        base: Value,
        index: Value,
        intrinsic: PayloadIntrinsic,
        result: TypeHandle,
    ) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![base, index], 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_INTRINSIC.clone(), IntrinsicAttr(intrinsic));
        op
    }

    /// The storage the read reads.
    pub fn intrinsic(&self, ctx: &Context) -> Option<PayloadIntrinsic> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<IntrinsicAttr>(&ATTR_KEY_MOJITO_INTRINSIC)
            .map(|intrinsic| intrinsic.0)
    }
}

/// SG1: the read names the storage it reads. Its base is that storage, its
/// index an `Int`, and its result an element ([`verify::verify_storage_read`]).
impl Verify for StorageGetOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(intrinsic) = self.intrinsic(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`mojito.storage_get` names the storage it reads"
            );
        };
        verify::verify_storage_read(ctx, *self, intrinsic)
    }
}

/// The `!lit.ref` a slot holding `referent` is: mutable, in the generic
/// address space, under the untracked origin, as MIR's slot carries no
/// origin of its own.
pub fn slot_type(ctx: &Context, referent: &Ty) -> Result<TypeHandle> {
    import_type(
        ctx,
        &Ty::new(TyKind::Ref(RefTy {
            referent: referent.clone(),
            origin: Origin::Untracked { mutable: true },
            mutability: Mutability::Mutable,
            address_space: AddressSpaceSlot::GENERIC,
        })),
    )
}

/// The referent of the `!lit.ref` `ty`; `None` for any other type.
pub fn referent(ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
    read::<RefType>(ctx, ty).map(|reference| reference.referent)
}

/// Whether `value` is a slot: a `lit.var.decl`, or an argument of the
/// entry block of a body keeping its slots, a parameter slot.
pub fn is_slot(ctx: &Context, value: Value) -> bool {
    if let Some(op) = value.defining_op() {
        return Operation::is_op::<VarDeclOp>(op, ctx);
    }
    value
        .defining_block()
        .and_then(|block| block.deref(ctx).get_parent_op(ctx))
        .is_some_and(|parent| {
            Operation::is_op::<GeneratorOp>(parent, ctx)
                && parent
                    .deref(ctx)
                    .attributes
                    .0
                    .contains_key(&ATTR_KEY_MOJITO_SLOTS)
        })
}

/// Whether `op` is a place's step, which only the access, reference, or
/// loan it leads to reads.
pub fn is_place_step(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<RefStructGerOp>(op, ctx) || Operation::is_op::<RefProjectOp>(op, ctx)
}

/// The value `reference`, a place's reference, is reached from by its
/// steps: the place's root slot.
pub fn place_root(ctx: &Context, reference: Value) -> Value {
    let mut at = reference;
    while let Some(step) = at.defining_op().filter(|step| is_place_step(ctx, *step)) {
        at = step.deref(ctx).get_operand(0);
    }
    at
}

/// Whether `value` is a place's reference: a slot, or a step's result.
pub fn is_place_reference(ctx: &Context, value: Value) -> bool {
    is_slot(ctx, value) || value.defining_op().is_some_and(|op| is_place_step(ctx, op))
}

/// Give `op` the `mojito.place` `place`, what the place it accesses
/// keeps beyond its steps.
pub fn set_place(ctx: &Context, op: Ptr<Operation>, place: PlaceAttr) {
    op.deref_mut(ctx)
        .attributes
        .set(ATTR_KEY_MOJITO_PLACE.clone(), place);
}

/// The `mojito.place` `op` carries; `None` without one.
pub fn carried_place(ctx: &Context, op: Ptr<Operation>) -> Option<PlaceAttr> {
    op.deref(ctx)
        .attributes
        .get::<PlaceAttr>(&ATTR_KEY_MOJITO_PLACE)
        .cloned()
}

/// The slots of a body keeping them, declared into its entry block `block`.
///
/// Each of the first `params` is its block argument, and each other a
/// `lit.var.decl` at the block's end, in slot order, each named `v<N>`.
/// The values stand for the slots by `VarId`, and the parameter slots'
/// names and bindings are the generator's [`SlotsAttr`].
///
/// # Errors
///
/// A slot type that does not import.
pub fn declare_slots(
    ctx: &mut Context,
    block: Ptr<BasicBlock>,
    slots: &[(PayloadVar, &Ty)],
    params: usize,
) -> Result<(Vec<Value>, SlotsAttr)> {
    let mut values = Vec::with_capacity(slots.len());
    for (slot, (var, ty)) in slots.iter().enumerate() {
        let value = if slot < params {
            block.deref(ctx).get_argument(slot)
        } else {
            let ty = slot_type(ctx, ty)?;
            let decl = VarDeclOp::new(ctx, VarAttr(var.clone()), ty);
            decl.get_operation().insert_at_back(block, ctx);
            decl.get_result(ctx)
        };
        value.set_name(ctx, Some(Identifier::try_from(format!("s{slot}"))?));
        values.push(value);
    }
    let params = slots.iter().take(params).map(|(var, _)| var.clone());
    Ok((values, SlotsAttr(params.collect())))
}

/// A step's operand and result are references.
pub(crate) fn verify_reference_step(ctx: &Context, op: Ptr<Operation>) -> Result<()> {
    let operation = op.deref(ctx);
    let base = operation.get_operand(0).get_type(ctx);
    let result = operation.get_result(0).get_type(ctx);
    if referent(ctx, base).is_none() || referent(ctx, result).is_none() {
        return verify_err!(
            operation.loc(),
            "`{}` projects a reference to a reference, not a {} to a {}",
            op_name(ctx, op),
            base.disp(ctx),
            result.disp(ctx)
        );
    }
    Ok(())
}

pub(crate) mod verify;

#[cfg(test)]
mod tests;
