//! Gaps of MIR's loan markers, which a body keeps until `lower-lit` erases
//! them after drop elaboration.
//!
//! Upstream holds no op for a loan or an interior invalidation: the state
//! they mark lives inside `CheckLifetimes`, which derives it from the
//! origins of the references it walks. MIR's ownership analyses read it
//! from these markers instead, so a body crossing before them keeps:
//!
//! - `mojito.loans_establish` ([`LoansEstablishOp`]): MIR's
//!   `loans.establish`, one generation of the loans a reference slot holds,
//!   each a place's reference ([`LoansAttr`]);
//! - `mojito.interiors_invalidate` ([`InteriorsInvalidateOp`]): MIR's
//!   `interiors.invalidate`, the end of the generations held below an
//!   interior origin of a slot ([`InvalidateAttr`]).
//!
//! Each slot a marker names (the reference, an interior's root, the slot
//! an invalidation spares) is an operand, so it follows the slot's value.
//! Each marker yields MIR's `marker` register.

use pliron::builtin::op_interfaces::{NRegionsInterface, NResultsInterface, OneResultInterface};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{CloneAttributeIntoContext, CloneIntoContext, StableHash, format};
use pliron::derive::{pliron_attr, pliron_op};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::value::Value;
use pliron::verify_err;

use crate::hlcf::ops::new_op;
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::lit::origin::PayloadSeg;
use crate::mojito::slot::{is_place_reference, is_slot, place_root};

pliron::dict_key!(
    /// The key of a `mojito.loans_establish`'s [`LoansAttr`].
    ATTR_KEY_MOJITO_LOANS,
    "mojito_loans"
);
pliron::dict_key!(
    /// The key of a `mojito.interiors_invalidate`'s [`InvalidateAttr`].
    ATTR_KEY_MOJITO_INVALIDATE,
    "mojito_invalidate"
);

/// An interior origin's path below its root slot, when there is one.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum OptionalPath {
    Absent,
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    Some(Vec<PayloadSeg>),
}

impl OptionalPath {
    /// Whether the path is present, which names its root as an operand.
    pub const fn is_some(&self) -> bool {
        matches!(self, Self::Some(_))
    }
}

/// One loan: whether it is mutable, shared, or a call's setup loan; what
/// its place keeps beyond its steps, as [`crate::mojito::slot::PlaceAttr`]
/// does; and its interior generation's path, its root an operand.
#[format(
    "`<` $mutable `, ` $shared `, ` $setup `, ` $root_ty `, ` $ty `, ` $through `, ` $interior `>`"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadLoan {
    pub mutable: bool,
    pub shared: bool,
    pub setup: bool,
    pub root_ty: OptionalType,
    pub ty: OptionalType,
    pub through: OptionalNumber,
    pub interior: OptionalPath,
}

/// `mojito.loans<[loan, …], dest_interior>`: a generation's loans, in
/// order, and the path of the interior domain of the reference holding
/// them, if any.
#[pliron_attr(
    name = "mojito.loans",
    format = "`<[` vec($loans, CharSpace(`,`)) `], ` $dest_interior `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct LoansAttr {
    pub loans: Vec<PayloadLoan>,
    pub dest_interior: OptionalPath,
}

impl LoansAttr {
    /// How many interior roots the op names: one per loan holding an
    /// interior, then the reference's own domain's.
    pub fn interior_roots(&self) -> usize {
        self.loans
            .iter()
            .filter(|loan| loan.interior.is_some())
            .count()
            + usize::from(self.dest_interior.is_some())
    }
}

/// `mojito.invalidate<[path], include_base_generation>`: the interior
/// origin an invalidation ends the generations below, its root an
/// operand, and whether it also ends the generation named at it.
#[pliron_attr(
    name = "mojito.invalidate",
    format = "`<[` vec($path, CharSpace(`,`)) `], ` $include_base_generation `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct InvalidateAttr {
    pub path: Vec<PayloadSeg>,
    pub include_base_generation: bool,
}

/// `mojito.loans_establish`: one generation of the loans its first
/// operand, a slot, holds. Its operands are that slot, each loan's place
/// reference, then the root slot of each interior its [`LoansAttr`] names.
#[pliron_op(
    name = "mojito.loans_establish",
    format,
    interfaces = [NRegionsInterface<0>, NResultsInterface<1>, OneResultInterface]
)]
pub struct LoansEstablishOp;

impl LoansEstablishOp {
    /// The loans `loans` held by `reference`, each loan's place reference
    /// among `places` and each interior's root among `roots`, yielding
    /// the marker typed `marker`.
    pub fn new(
        ctx: &mut Context,
        reference: Value,
        places: Vec<Value>,
        roots: Vec<Value>,
        loans: LoansAttr,
        marker: TypeHandle,
    ) -> Self {
        let operands = std::iter::once(reference)
            .chain(places)
            .chain(roots)
            .collect();
        let op: Self = new_op(ctx, vec![marker], operands, 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_LOANS.clone(), loans);
        op
    }

    /// The loans and the reference's interior domain.
    pub fn loans(&self, ctx: &Context) -> Option<LoansAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<LoansAttr>(&ATTR_KEY_MOJITO_LOANS)
            .cloned()
    }
}

/// LE1 to LE6: the op carries at least one loan, takes the reference, a
/// place reference per loan, and a root per interior, and the reference
/// and each root are slots. A loan's interior is below its place's root,
/// but for a place reached through a reference, and names a generation, a
/// `Subtree` only last; the reference's own is below the reference, and
/// names one exactly.
impl Verify for LoansEstablishOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(loans) = self.loans(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`mojito.loans_establish` carries its `mojito.loans`"
            );
        };
        let operands: Vec<Value> = self.get_operation().deref(ctx).operands().collect();
        let count = loans.loans.len();
        if count == 0 {
            return verify_err!(
                self.loc(ctx),
                "`mojito.loans_establish` establishes at least one loan"
            );
        }
        let expected = 1 + count + loans.interior_roots();
        if operands.len() != expected {
            return verify_err!(
                self.loc(ctx),
                "`mojito.loans_establish` of {count} loans takes {expected} operands, not {}",
                operands.len()
            );
        }
        let (slots, places): (Vec<_>, Vec<_>) = operands
            .iter()
            .enumerate()
            .partition(|(index, _)| *index == 0 || *index > count);
        if slots.iter().any(|(_, slot)| !is_slot(ctx, **slot)) {
            return verify_err!(
                self.loc(ctx),
                "`mojito.loans_establish` names its reference and each interior root by a slot"
            );
        }
        if places
            .iter()
            .any(|(_, place)| !is_place_reference(ctx, **place))
        {
            return verify_err!(
                self.loc(ctx),
                "`mojito.loans_establish` lends each place by its reference"
            );
        }
        let LoanOperands {
            reference,
            places,
            roots,
        } = LoanOperands::of(ctx, self.get_operation(), count);
        let mut roots = roots.into_iter();
        for (loan, place) in loans.loans.iter().zip(places) {
            let OptionalPath::Some(path) = &loan.interior else {
                continue;
            };
            let reached = matches!(loan.through, OptionalNumber::Some(_));
            if roots.next() != Some(place_root(ctx, place)) && !reached {
                return verify_err!(
                    self.loc(ctx),
                    "`mojito.loans_establish` lends an interior below a slot that is not its place's root"
                );
            }
            if !path.iter().any(is_generation) {
                return verify_err!(
                    self.loc(ctx),
                    "`mojito.loans_establish` lends an interior whose path names no generation"
                );
            }
            if path.iter().rev().skip(1).any(is_subtree) {
                return verify_err!(
                    self.loc(ctx),
                    "`mojito.loans_establish` lends an interior whose path goes on below a `Subtree`"
                );
            }
        }
        if let OptionalPath::Some(path) = &loans.dest_interior {
            if roots.next() != reference {
                return verify_err!(
                    self.loc(ctx),
                    "`mojito.loans_establish` holds its loans at an interior below a slot that is not its reference"
                );
            }
            if path.is_empty() || path.iter().any(is_subtree) {
                return verify_err!(
                    self.loc(ctx),
                    "`mojito.loans_establish` holds its loans at an interior whose path names no one generation"
                );
            }
        }
        Ok(())
    }
}

/// A [`LoansEstablishOp`]'s operands, by role.
pub struct LoanOperands {
    pub reference: Option<Value>,
    pub places: Vec<Value>,
    pub roots: Vec<Value>,
}

impl LoanOperands {
    /// The operands of `op`, a [`LoansEstablishOp`] of `count` loans: its
    /// reference, its loans' places, and its interior roots.
    pub fn of(ctx: &Context, op: Ptr<Operation>, count: usize) -> Self {
        let operands: Vec<Value> = op.deref(ctx).operands().collect();
        let (head, roots) = operands.split_at((1 + count).min(operands.len()));
        Self {
            reference: head.first().copied(),
            places: head.iter().skip(1).copied().collect(),
            roots: roots.to_vec(),
        }
    }
}

/// `mojito.interiors_invalidate`: the end of the generations held below
/// the interior origin its [`InvalidateAttr`] names under its first
/// operand, a slot, sparing its second, a slot, when it has one.
#[pliron_op(
    name = "mojito.interiors_invalidate",
    format,
    interfaces = [NRegionsInterface<0>, NResultsInterface<1>, OneResultInterface]
)]
pub struct InteriorsInvalidateOp;

impl InteriorsInvalidateOp {
    /// The invalidation below `root` of `invalidate`, sparing `except`,
    /// yielding the marker typed `marker`.
    pub fn new(
        ctx: &mut Context,
        root: Value,
        except: Option<Value>,
        invalidate: InvalidateAttr,
        marker: TypeHandle,
    ) -> Self {
        let operands = std::iter::once(root).chain(except).collect();
        let op: Self = new_op(ctx, vec![marker], operands, 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_INVALIDATE.clone(), invalidate);
        op
    }

    /// The interior origin's path and whether its own generation ends.
    pub fn invalidate(&self, ctx: &Context) -> Option<InvalidateAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<InvalidateAttr>(&ATTR_KEY_MOJITO_INVALIDATE)
            .cloned()
    }
}

/// II1 to II3: the op carries its interior origin, names its root and the
/// slot it spares, if any, by slots, and names a generation when it ends
/// the one at its path.
impl Verify for InteriorsInvalidateOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(invalidate) = self.invalidate(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`mojito.interiors_invalidate` carries its `mojito.invalidate`"
            );
        };
        let operation = self.get_operation();
        let operands: Vec<Value> = operation.deref(ctx).operands().collect();
        if !(1..=2).contains(&operands.len()) || !operands.iter().all(|slot| is_slot(ctx, *slot)) {
            return verify_err!(
                self.loc(ctx),
                "`mojito.interiors_invalidate` names its root, and the slot it spares, by slots"
            );
        }
        let named = |segment: &PayloadSeg| matches!(segment, PayloadSeg::Interior(_));
        if invalidate.include_base_generation && !invalidate.path.iter().any(named) {
            return verify_err!(
                self.loc(ctx),
                "`mojito.interiors_invalidate` ends the generation at a path that names none"
            );
        }
        Ok(())
    }
}

/// Whether `segment` names an interior generation, or every one below it.
const fn is_generation(segment: &PayloadSeg) -> bool {
    matches!(segment, PayloadSeg::Interior(_) | PayloadSeg::Subtree)
}

const fn is_subtree(segment: &PayloadSeg) -> bool {
    matches!(segment, PayloadSeg::Subtree)
}

#[cfg(test)]
mod tests;
