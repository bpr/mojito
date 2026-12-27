//! Upstream POP's atomic ops (`POPOps.td`).
//!
//! They are `pop.atomic.rmw`, `pop.atomic.cmpxchg`, and `pop.fence`, spelled
//! `pop.atomic_rmw` and `pop.atomic_cmpxchg` as Pliron's op names are
//! identifiers, and an atomic `pop.load` or `pop.store`, the memory op
//! carrying an `ordering` ([`crate::pop::memory`]). There is one op per
//! `AtomicOp`.
//!
//! An ordering is upstream's `#pop.atomic_ordering<…>`
//! ([`AtomicOrderingAttr`]) when it is closed, and a template's
//! `kgen.param_expr` over the attribute its `Ordering.__mlir_attr()`
//! denotes, which the elaborator closes per instance, with its constant
//! form gap ([`Ordering`]). A `syncscope` is a constant typed
//! `!kgen.string`, as upstream's `AttrOfType<KGEN_StringType>`. Each op
//! reads and writes ([`MemoryEffectsInterface`]).
//!
//! As the memory ops' gap (`docs/notes/hlcf-dialect.md` §Memory), an
//! address is a `!lit.ref` or a `Pointer` as well as upstream's
//! `!kgen.pointer` ([`address_element`]), and its element is compared as
//! `LowerLIT` lowers it, a `Scalar`'s storage held as the `Scalar`
//! ([`atomic_holds`]).

use pliron::builtin::attributes::UnitAttr;
use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneResultInterface,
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
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_ast::ast::Dtype;
use mojito_types::ct::CtValue;
use mojito_types::mlir::{AtomicBinOp, AtomicOp, AtomicOrdering};

use super::memory::address_element;
use crate::effects::{Effects, MemoryEffectsInterface, side_effects};
use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::new_op;
use crate::kgen::constant::{
    Constant, ConstantAttr, constant_of, export_constant, import_constant, set_constant,
};
use crate::kgen::param::value::PayloadValue;
use crate::kgen::types::{
    DeferredType, SimdDtypeSlot, SimdType, SimdWidthSlot, StringType, StructType as KgenStructType,
};
use crate::mojito::foreign::{
    ATTR_KEY_MOJITO_FAILURE_ORDERING_FORM, ATTR_KEY_MOJITO_ORDERING_FORM,
    ATTR_KEY_MOJITO_SYNCSCOPE_FORM,
};
use crate::type_facts::atomic_holds;
use crate::types::{ExportContext, PayloadDtype, dyn_cast};
use crate::value::Const;

pliron::dict_key!(
    /// The key of an atomic op's ordering ([`Ordering`]): a `pop.load`'s, a
    /// `pop.store`'s, a `pop.atomic_rmw`'s, or a `pop.fence`'s.
    ATTR_KEY_ORDERING,
    "ordering"
);
pliron::dict_key!(
    /// The key of a `pop.atomic_cmpxchg`'s success ordering ([`Ordering`]).
    ATTR_KEY_SUCCESS_ORDERING,
    "success_ordering"
);
pliron::dict_key!(
    /// The key of a `pop.atomic_cmpxchg`'s failure ordering ([`Ordering`]).
    ATTR_KEY_FAILURE_ORDERING,
    "failure_ordering"
);
pliron::dict_key!(
    /// The key of an atomic op's synchronization scope, a constant typed
    /// `!kgen.string` ([`ConstantAttr`]).
    ATTR_KEY_SYNCSCOPE,
    "syncscope"
);
pliron::dict_key!(
    /// The key of a `pop.atomic_rmw`'s combination ([`AtomicBinOpAttr`]).
    ATTR_KEY_BIN_OP,
    "bin_op"
);
pliron::dict_key!(
    /// The key of a `pop.atomic_cmpxchg`'s `weak` unit, present when the
    /// exchange may fail spuriously.
    ATTR_KEY_WEAK,
    "weak"
);

/// `#pop.atomic_ordering<…>`: upstream's `POP_AtomicOrderingAttr`, a
/// closed ordering.
#[pliron_attr(name = "pop.atomic_ordering", format = "`<` $0 `>`", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct AtomicOrderingAttr(pub PayloadOrdering);

/// A `#pop.atomic_ordering`'s ordering, upstream's `POP_AtomicOrdering`.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadOrdering {
    NotAtomic,
    Unordered,
    Monotonic,
    Acquire,
    Release,
    AcqRel,
    SeqCst,
}

impl PayloadOrdering {
    /// The payload of `ordering`.
    pub const fn import(ordering: AtomicOrdering) -> Self {
        match ordering {
            AtomicOrdering::NotAtomic => Self::NotAtomic,
            AtomicOrdering::Unordered => Self::Unordered,
            AtomicOrdering::Monotonic => Self::Monotonic,
            AtomicOrdering::Acquire => Self::Acquire,
            AtomicOrdering::Release => Self::Release,
            AtomicOrdering::AcqRel => Self::AcqRel,
            AtomicOrdering::SeqCst => Self::SeqCst,
        }
    }

    /// The ordering this payload stands for.
    pub const fn export(self) -> AtomicOrdering {
        match self {
            Self::NotAtomic => AtomicOrdering::NotAtomic,
            Self::Unordered => AtomicOrdering::Unordered,
            Self::Monotonic => AtomicOrdering::Monotonic,
            Self::Acquire => AtomicOrdering::Acquire,
            Self::Release => AtomicOrdering::Release,
            Self::AcqRel => AtomicOrdering::AcqRel,
            Self::SeqCst => AtomicOrdering::SeqCst,
        }
    }
}

/// `#pop.bin_op<…>`: upstream's `POP_AtomicBinOpAttr`, how a `pop.atomic_rmw`
/// combines the held value with its operand. It holds five of upstream's nine
/// combinations.
#[pliron_attr(name = "pop.bin_op", format = "`<` $0 `>`", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct AtomicBinOpAttr(pub PayloadBinOp);

/// A `#pop.bin_op`'s combination.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadBinOp {
    Xchg,
    Add,
    Sub,
    Max,
    Min,
}

impl PayloadBinOp {
    /// The payload of `op`.
    pub const fn import(op: AtomicBinOp) -> Self {
        match op {
            AtomicBinOp::Xchg => Self::Xchg,
            AtomicBinOp::Add => Self::Add,
            AtomicBinOp::Sub => Self::Sub,
            AtomicBinOp::Max => Self::Max,
            AtomicBinOp::Min => Self::Min,
        }
    }

    /// The combination this payload stands for.
    pub const fn export(self) -> AtomicBinOp {
        match self {
            Self::Xchg => AtomicBinOp::Xchg,
            Self::Add => AtomicBinOp::Add,
            Self::Sub => AtomicBinOp::Sub,
            Self::Max => AtomicBinOp::Max,
            Self::Min => AtomicBinOp::Min,
        }
    }
}

/// An atomic op's ordering: upstream's closed attribute, or a template's
/// constant the elaborator closes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ordering {
    Known(AtomicOrdering),
    Constant(Constant),
}

impl Ordering {
    /// The ordering standing for `k`: a closed `#pop.atomic_ordering<…>`
    /// is its attribute, any other constant its value attribute, typed
    /// `!kgen.deferred` as an untyped `__mlir_attr` is.
    pub fn import(ctx: &Context, k: &Const) -> Result<Self> {
        import_constant(ctx, k, DeferredType::get(ctx).into())
            .map(|constant| Self::of(ctx, &constant))
    }

    /// The ordering `constant` stands for, as [`Self::import`] reads one.
    pub fn of(ctx: &Context, constant: &Constant) -> Self {
        if let Some(PayloadValue::MlirAttr(attribute)) = constant.closed(ctx)
            && let Some(ordering) = AtomicOrdering::parse(attribute)
        {
            return Self::Known(ordering);
        }
        Self::Constant(constant.retyped(ctx, DeferredType::get(ctx).into()))
    }

    /// The constant this ordering stands for, the inverse of
    /// [`Ordering::import`].
    pub fn export(&self, ctx: &Context, params: &ExportContext) -> Result<Const> {
        match self {
            Self::Known(ordering) => Ok(Const::Value(CtValue::MlirAttr(format!(
                "{}{}>",
                mojito_types::mlir::ATOMIC_ORDERING_ATTRIBUTE_PREFIX,
                ordering.mnemonic()
            )))),
            Self::Constant(constant) => export_constant(ctx, params, constant),
        }
    }

    /// The closed ordering, if it is one.
    pub const fn known(&self) -> Option<AtomicOrdering> {
        match self {
            Self::Known(ordering) => Some(*ordering),
            Self::Constant(_) => None,
        }
    }
}

/// Set `ordering` on `op` under `key`, its form gap under `form_key`.
pub fn set_ordering(
    ctx: &Context,
    op: Ptr<Operation>,
    key: &Identifier,
    form_key: &Identifier,
    ordering: Ordering,
) {
    match ordering {
        Ordering::Known(ordering) => {
            op.deref_mut(ctx).attributes.set(
                key.clone(),
                AtomicOrderingAttr(PayloadOrdering::import(ordering)),
            );
        }
        Ordering::Constant(constant) => set_constant(ctx, op, key, form_key, constant),
    }
}

/// The ordering `op` holds under `key`, with its form gap under
/// `form_key`.
pub fn ordering_of(
    ctx: &Context,
    op: Ptr<Operation>,
    key: &Identifier,
    form_key: &Identifier,
) -> Option<Ordering> {
    let known = op
        .deref(ctx)
        .attributes
        .get::<AtomicOrderingAttr>(key)
        .map(|attr| attr.0.export());
    known.map_or_else(
        || constant_of(ctx, op, key, form_key).map(Ordering::Constant),
        |ordering| Some(Ordering::Known(ordering)),
    )
}

/// The ordering of an atomic access, rmw, or fence `op`: its `ordering`.
pub fn ordering(ctx: &Context, op: Ptr<Operation>) -> Option<Ordering> {
    ordering_of(ctx, op, &ATTR_KEY_ORDERING, &ATTR_KEY_MOJITO_ORDERING_FORM)
}

/// Set `ordering` as the `ordering` of an atomic access, rmw, or fence.
pub fn set_access_ordering(ctx: &Context, op: Ptr<Operation>, ordering: Ordering) {
    set_ordering(
        ctx,
        op,
        &ATTR_KEY_ORDERING,
        &ATTR_KEY_MOJITO_ORDERING_FORM,
        ordering,
    );
}

/// The synchronization scope `op` carries.
pub fn syncscope(ctx: &Context, op: Ptr<Operation>) -> Option<Constant> {
    constant_of(
        ctx,
        op,
        &ATTR_KEY_SYNCSCOPE,
        &ATTR_KEY_MOJITO_SYNCSCOPE_FORM,
    )
}

/// Set `scope` on `op` as its synchronization scope.
pub fn set_syncscope(ctx: &Context, op: Ptr<Operation>, scope: Constant) {
    set_constant(
        ctx,
        op,
        &ATTR_KEY_SYNCSCOPE,
        &ATTR_KEY_MOJITO_SYNCSCOPE_FORM,
        scope,
    );
}

/// The constant standing for the synchronization scope `k`, typed
/// `!kgen.string`.
pub fn import_syncscope(ctx: &Context, k: &Const) -> Result<Constant> {
    import_constant(ctx, k, StringType::get(ctx).into())
}

/// Upstream's verifier of an atomic `pop.load` or `pop.store` (`access`):
/// a closed `ordering` the access takes, and a `syncscope` only beside an
/// atomic one (AL1, AS1).
pub fn verify_access_ordering(op: &dyn Op, ctx: &Context, access: AtomicOp) -> Result<()> {
    let operation = op.get_operation();
    verify_scope(op, ctx)?;
    let scoped = syncscope(ctx, operation).is_some();
    let ordering = match ordering(ctx, operation) {
        Some(ordering) => {
            verify_ordering(op, ctx, access, "ordering", &ordering)?;
            ordering.known()
        }
        None => Some(AtomicOrdering::NotAtomic),
    };
    if let Some(ordering) = ordering
        && let Some(reason) = access.ordering_error(ordering, None, scoped)
    {
        return verify_err!(op.loc(ctx), "{reason}");
    }
    Ok(())
}

/// Whether `op` is an atomic `pop.load` or `pop.store`: it carries an
/// `ordering`.
pub fn is_atomic_access(ctx: &Context, op: Ptr<Operation>) -> bool {
    ordering(ctx, op).is_some()
}

/// `pop.atomic.rmw`: the value its address operand 0 addresses, replaced by
/// its `bin_op` of that value and operand 1, atomically.
#[pliron_op(
    name = "pop.atomic_rmw",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<2>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct AtomicRmwOp;

impl AtomicRmwOp {
    /// `bin_op` of what `address` addresses and `value`, yielding the
    /// replaced value, typed `result`, at `ordering`.
    pub fn new(
        ctx: &mut Context,
        bin_op: AtomicBinOp,
        address: Value,
        value: Value,
        result: TypeHandle,
        ordering: Ordering,
    ) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![address, value], 0);
        op.get_operation().deref_mut(ctx).attributes.set(
            ATTR_KEY_BIN_OP.clone(),
            AtomicBinOpAttr(PayloadBinOp::import(bin_op)),
        );
        set_access_ordering(ctx, op.get_operation(), ordering);
        op
    }

    /// The combination.
    pub fn bin_op(&self, ctx: &Context) -> Option<AtomicBinOp> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<AtomicBinOpAttr>(&ATTR_KEY_BIN_OP)
            .map(|attr| attr.0.export())
    }
}

/// Upstream's `bin_op` and `ordering` (RM1), `PointerElementType` between
/// the address and the value (RM2), `AllTypesMatch` between the value and
/// the result (RM3), and its `UnboundOrArithmeticScalar` value (RM4).
impl Verify for AtomicRmwOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let operation = self.get_operation();
        let (Some(bin_op), Some(ordering)) = (self.bin_op(ctx), ordering(ctx, operation)) else {
            return verify_err!(
                self.loc(ctx),
                "`pop.atomic_rmw` carries its `bin_op` and `ordering`"
            );
        };
        verify_ordering(self, ctx, AtomicOp::Rmw(bin_op), "ordering", &ordering)?;
        verify_scope(self, ctx)?;
        let (address, value) = {
            let operation = operation.deref(ctx);
            (
                operation.get_operand(0).get_type(ctx),
                operation.get_operand(1).get_type(ctx),
            )
        };
        verify_element(self, ctx, address, value, "value")?;
        let result = self.result_type(ctx);
        if result != value {
            return verify_err!(
                self.loc(ctx),
                "`pop.atomic_rmw` yields its value's type {}, not {}",
                value.disp(ctx),
                result.disp(ctx)
            );
        }
        verify_scalar(self, ctx, value, Lanes::Arithmetic)
    }
}

/// `pop.atomic.cmpxchg`: where its address operand 0 addresses operand 1,
/// store operand 2 there, atomically, yielding the held value beside whether
/// it stored.
#[pliron_op(
    name = "pop.atomic_cmpxchg",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<3>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct AtomicCmpxchgOp;

impl AtomicCmpxchgOp {
    /// The exchange of `desired` for `expected` where `address` addresses,
    /// typed `result`, at `success` and `failure`; `weak` when it may fail
    /// spuriously.
    pub fn new(
        ctx: &mut Context,
        address: Value,
        expected: Value,
        desired: Value,
        result: TypeHandle,
        (success, failure): (Ordering, Ordering),
        weak: bool,
    ) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![address, expected, desired], 0);
        let operation = op.get_operation();
        set_ordering(
            ctx,
            operation,
            &ATTR_KEY_SUCCESS_ORDERING,
            &ATTR_KEY_MOJITO_ORDERING_FORM,
            success,
        );
        set_ordering(
            ctx,
            operation,
            &ATTR_KEY_FAILURE_ORDERING,
            &ATTR_KEY_MOJITO_FAILURE_ORDERING_FORM,
            failure,
        );
        if weak {
            operation
                .deref_mut(ctx)
                .attributes
                .set(ATTR_KEY_WEAK.clone(), UnitAttr::new());
        }
        op
    }

    /// The success ordering.
    pub fn success_ordering(&self, ctx: &Context) -> Option<Ordering> {
        ordering_of(
            ctx,
            self.get_operation(),
            &ATTR_KEY_SUCCESS_ORDERING,
            &ATTR_KEY_MOJITO_ORDERING_FORM,
        )
    }

    /// The failure ordering.
    pub fn failure_ordering(&self, ctx: &Context) -> Option<Ordering> {
        ordering_of(
            ctx,
            self.get_operation(),
            &ATTR_KEY_FAILURE_ORDERING,
            &ATTR_KEY_MOJITO_FAILURE_ORDERING_FORM,
        )
    }

    /// Whether the exchange may fail spuriously.
    pub fn weak(&self, ctx: &Context) -> bool {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<UnitAttr>(&ATTR_KEY_WEAK)
            .is_some()
    }
}

/// Upstream's two orderings (CX1), `PointerElementType` between the
/// address and each value (CX2), `AllTypesMatch` between the values
/// (CX3), its `UnboundOrIndexOrInt` values (CX4), and `TypesMatchWith`
/// between the address and the result, a `!kgen.struct` of the element
/// and a `!kgen.scalar<bool>` (CX5).
impl Verify for AtomicCmpxchgOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let (Some(success), Some(failure)) =
            (self.success_ordering(ctx), self.failure_ordering(ctx))
        else {
            return verify_err!(
                self.loc(ctx),
                "`pop.atomic_cmpxchg` carries its `success_ordering` and `failure_ordering`"
            );
        };
        let exchange = AtomicOp::Cmpxchg {
            weak: self.weak(ctx),
        };
        verify_ordering(self, ctx, exchange, "success_ordering", &success)?;
        verify_ordering(self, ctx, exchange, "failure_ordering", &failure)?;
        verify_scope(self, ctx)?;
        let (address, expected, desired) = {
            let operation = self.get_operation().deref(ctx);
            (
                operation.get_operand(0).get_type(ctx),
                operation.get_operand(1).get_type(ctx),
                operation.get_operand(2).get_type(ctx),
            )
        };
        verify_element(self, ctx, address, expected, "compared value")?;
        verify_element(self, ctx, address, desired, "new value")?;
        if expected != desired {
            return verify_err!(
                self.loc(ctx),
                "`pop.atomic_cmpxchg` compares and stores one type, not {} and {}",
                expected.disp(ctx),
                desired.disp(ctx)
            );
        }
        verify_scalar(self, ctx, expected, Lanes::IndexOrInt)?;
        let result = self.result_type(ctx);
        let flag = SimdType::get(
            ctx,
            SimdWidthSlot::Known(1),
            SimdDtypeSlot::Known(PayloadDtype(Dtype::Bool)),
        );
        let fits = dyn_cast::<KgenStructType>(ctx, result).is_some_and(|pair| {
            matches!(pair.0.as_slice(), [held, stored]
                if atomic_holds(ctx, *held, expected) && *stored == flag.into())
        });
        if !fits {
            return verify_err!(
                self.loc(ctx),
                "`pop.atomic_cmpxchg` yields a `!kgen.struct` of its element and a \
                 `!kgen.scalar<bool>`, not {}",
                result.disp(ctx)
            );
        }
        Ok(())
    }
}

/// `pop.fence`: the happens-before edges its `ordering` names.
#[pliron_op(
    name = "pop.fence",
    format,
    interfaces = [NRegionsInterface<0>, NOpdsInterface<0>, NResultsInterface<0>]
)]
pub struct FenceOp;

impl FenceOp {
    /// A fence at `ordering`.
    pub fn new(ctx: &mut Context, ordering: Ordering) -> Self {
        let op: Self = new_op(ctx, Vec::new(), Vec::new(), 0);
        set_access_ordering(ctx, op.get_operation(), ordering);
        op
    }
}

/// Upstream's `ordering` (FE1) and its verifier: a closed ordering is
/// acquire, release, `acq_rel`, or `seq_cst` (FE2).
impl Verify for FenceOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(fence) = ordering(ctx, self.get_operation()) else {
            return verify_err!(self.loc(ctx), "`pop.fence` carries its `ordering`");
        };
        verify_ordering(self, ctx, AtomicOp::Fence, "ordering", &fence)?;
        verify_scope(self, ctx)?;
        if let Some(ordering) = fence.known()
            && let Some(reason) = AtomicOp::Fence.ordering_error(ordering, None, false)
        {
            return verify_err!(self.loc(ctx), "{reason}");
        }
        Ok(())
    }
}

/// Declare `$op`'s effects: it reads and writes.
macro_rules! atomic_effects {
    ($op:ident) => {
        #[op_interface_impl]
        impl MemoryEffectsInterface for $op {
            fn effects(&self, _ctx: &Context) -> Effects {
                Effects::READS.with(Effects::WRITES)
            }
        }

        #[op_interface_impl]
        impl SideEffects for $op {
            fn has_side_effects(&self, ctx: &Context) -> bool {
                side_effects(self.effects(ctx))
            }
        }
    };
}

atomic_effects!(AtomicRmwOp);
atomic_effects!(AtomicCmpxchgOp);
atomic_effects!(FenceOp);

/// The dtypes an atomic value's lanes may be.
#[derive(Clone, Copy)]
enum Lanes {
    /// Upstream's `UnboundOrArithmeticScalar`: index, integral, or float.
    Arithmetic,
    /// Upstream's `UnboundOrIndexOrInt`: index or integral.
    IndexOrInt,
}

/// `ordering`, the `attribute` of `op`, an `access`, is an ordering or a
/// parameter an instance closes (AO1). Upstream's op has no such property
/// when an instance closes the parameter to another attribute.
fn verify_ordering(
    op: &dyn Op,
    ctx: &Context,
    access: AtomicOp,
    attribute: &str,
    ordering: &Ordering,
) -> Result<()> {
    let Ordering::Constant(constant) = ordering else {
        return Ok(());
    };
    if constant.value.value(ctx).is_some() {
        return verify_err!(
            op.loc(ctx),
            "'{}' op requires attribute '{attribute}'",
            access.name()
        );
    }
    Ok(())
}

/// A `syncscope` is a constant typed `!kgen.string`, upstream's
/// `AttrOfType<KGEN_StringType>` (SC1).
fn verify_scope(op: &dyn Op, ctx: &Context) -> Result<()> {
    let Some(scope) = syncscope(ctx, op.get_operation()) else {
        return Ok(());
    };
    let ty = scope.value.ty(ctx);
    if matches!(scope.value, ConstantAttr::Param(_)) && ty == StringType::get(ctx).into() {
        return Ok(());
    }
    verify_err!(
        op.loc(ctx),
        "`{}`'s `syncscope` is a `!kgen.string`, not {}",
        op_name(ctx, op.get_operation()),
        ty.disp(ctx)
    )
}

/// `value`, an op's `what`, is the element its `address` addresses.
fn verify_element(
    op: &dyn Op,
    ctx: &Context,
    address: TypeHandle,
    value: TypeHandle,
    what: &str,
) -> Result<()> {
    let name = op_name(ctx, op.get_operation());
    let Some(element) = address_element(ctx, address) else {
        return verify_err!(
            op.loc(ctx),
            "`{name}` addresses a `!kgen.pointer`, a `!lit.ref`, or a `Pointer`, not {}",
            address.disp(ctx)
        );
    };
    if !atomic_holds(ctx, value, element) {
        return verify_err!(
            op.loc(ctx),
            "`{name}`'s {what} is a {}, not the element type {}",
            value.disp(ctx),
            element.disp(ctx)
        );
    }
    Ok(())
}

/// `ty` is a `!kgen.scalar` of `lanes`, or of a dtype a template's
/// parameter leaves open.
fn verify_scalar(op: &dyn Op, ctx: &Context, ty: TypeHandle, lanes: Lanes) -> Result<()> {
    let admitted = dyn_cast::<SimdType>(ctx, ty).is_some_and(|simd| {
        simd.width == SimdWidthSlot::Known(1)
            && match simd.dtype {
                SimdDtypeSlot::Known(PayloadDtype(dtype)) => match lanes {
                    Lanes::Arithmetic => dtype.is_integral() || dtype.is_float(),
                    Lanes::IndexOrInt => dtype.is_integral(),
                },
                SimdDtypeSlot::Address => false,
                SimdDtypeSlot::Expr(_) => true,
            }
    });
    if admitted {
        return Ok(());
    }
    let kinds = match lanes {
        Lanes::Arithmetic => "an index, integral, or float",
        Lanes::IndexOrInt => "an index or integral",
    };
    verify_err!(
        op.loc(ctx),
        "`{}` takes {kinds} `!kgen.scalar`, not {}",
        op_name(ctx, op.get_operation()),
        ty.disp(ctx)
    )
}

#[cfg(test)]
mod tests;
