//! Upstream KGEN's conformance tables (`KGENOps.td`): `kgen.conformance`,
//! a struct's table for one trait, and `kgen.witness`, one requirement
//! and the member satisfying it.
//!
//! Upstream nests them in the `kgen.struct.generator` `LowerLIT` makes of a
//! `lit.struct.decl`; the struct declaration holds both its declared form and
//! its tables, so here they sit in the `lit.struct_decl`
//! ([`crate::lit::structs`]). `traitSymbol` and a witness's requirement are
//! Mojito's strings, as a generator's `mojito_symbol` is. A table's
//! `constraint` is the `mojito.conditions` gap ([`ConditionsAttr`]), present
//! exactly when the declaration pass synthesized an answer for the trait.
//!
//! A trait declaration's parents are upstream's `#kgen.trait_symbols`
//! ([`TraitSymbolsAttr`]), Mojito's strings.

use pliron::builtin::attributes::StringAttr;
use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, NoTerminatorInterface,
    OneRegionInterface, SingleBlockRegionInterface,
};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, pliron_attr, pliron_op,
};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::verify_err;

use crate::lit::structs::StructDeclOp;
use crate::mojito::{ATTR_KEY_MOJITO_SYMBOL, ConditionsAttr};

pliron::dict_key!(
    /// The key of a `kgen.conformance`'s trait, a string.
    ATTR_KEY_TRAIT_SYMBOL,
    "traitSymbol"
);
pliron::dict_key!(
    /// The key of a `kgen.conformance`'s [`ConditionsAttr`].
    ATTR_KEY_CONSTRAINT,
    "constraint"
);
pliron::dict_key!(
    /// The key of a `kgen.witness`'s member symbol, a string, of a
    /// `lit.alias_decl`'s value, and of a `kgen.param_constant`'s.
    ATTR_KEY_VALUE,
    "value"
);

/// `kgen.conformance`: a struct's conformance table for one trait, its
/// body the `kgen.witness` entries.
#[pliron_op(
    name = "kgen.conformance",
    format,
    interfaces = [
        OneRegionInterface,
        SingleBlockRegionInterface,
        NoTerminatorInterface,
        NOpdsInterface<0>,
        NResultsInterface<0>
    ],
)]
pub struct ConformanceOp;

impl ConformanceOp {
    /// The table of `trait_name`, with `conditions` when the declaration pass
    /// synthesized an answer for it, its body empty.
    pub fn new(ctx: &mut Context, trait_name: &str, conditions: Option<ConditionsAttr>) -> Self {
        let op = crate::hlcf::ops::new_op::<Self>(ctx, vec![], vec![], 1);
        let block = pliron::basic_block::BasicBlock::new(ctx, None, vec![]);
        block.insert_at_front(op.get_region(ctx), ctx);
        let attributes = &mut op.get_operation().deref_mut(ctx).attributes;
        attributes.set(
            ATTR_KEY_TRAIT_SYMBOL.clone(),
            StringAttr::new(trait_name.to_string()),
        );
        if let Some(conditions) = conditions {
            attributes.set(ATTR_KEY_CONSTRAINT.clone(), conditions);
        }
        op
    }

    /// The trait the table is for.
    pub fn trait_name(&self, ctx: &Context) -> Option<String> {
        string(ctx, self.get_operation(), &ATTR_KEY_TRAIT_SYMBOL)
    }

    /// The table's conditions, when the declaration pass synthesized an
    /// answer.
    pub fn conditions(&self, ctx: &Context) -> Option<ConditionsAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<ConditionsAttr>(&ATTR_KEY_CONSTRAINT)
            .cloned()
    }

    /// Make the table the decided answer `conditions` alone, its witnesses
    /// dropped, as a struct instance holds one.
    pub(crate) fn decide(self, ctx: &mut Context, conditions: ConditionsAttr) {
        for witness in self.witnesses(ctx) {
            Operation::erase(witness.get_operation(), ctx);
        }
        let attributes = &mut self.get_operation().deref_mut(ctx).attributes;
        attributes.set(ATTR_KEY_CONSTRAINT.clone(), conditions);
    }

    /// The table's witnesses, in order.
    pub fn witnesses(&self, ctx: &Context) -> Vec<WitnessOp> {
        let block = self.get_body(ctx, 0);
        block
            .deref(ctx)
            .iter(ctx)
            .filter_map(|op| Operation::get_op::<WitnessOp>(op, ctx))
            .collect()
    }
}

impl Verify for ConformanceOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation();
        if !parent_is::<StructDeclOp>(ctx, op) {
            return verify_err!(self.loc(ctx), "a `kgen.conformance` sits in a struct");
        }
        if self.trait_name(ctx).is_none() {
            return verify_err!(self.loc(ctx), "a `kgen.conformance` names its trait");
        }
        let block = self.get_body(ctx, 0);
        if block
            .deref(ctx)
            .iter(ctx)
            .any(|inner| !Operation::is_op::<WitnessOp>(inner, ctx))
        {
            return verify_err!(
                self.loc(ctx),
                "a `kgen.conformance` holds `kgen.witness` entries alone"
            );
        }
        Ok(())
    }
}

/// `kgen.witness`: one requirement of a conformance table and the member
/// satisfying it.
#[pliron_op(
    name = "kgen.witness",
    format,
    interfaces = [NRegionsInterface<0>, NOpdsInterface<0>, NResultsInterface<0>],
)]
pub struct WitnessOp;

impl WitnessOp {
    /// The entry satisfying `requirement` with `member`.
    pub fn new(ctx: &mut Context, requirement: &str, member: &str) -> Self {
        let op = crate::hlcf::ops::new_op::<Self>(ctx, vec![], vec![], 0);
        let attributes = &mut op.get_operation().deref_mut(ctx).attributes;
        attributes.set(
            ATTR_KEY_MOJITO_SYMBOL.clone(),
            StringAttr::new(requirement.to_string()),
        );
        attributes.set(ATTR_KEY_VALUE.clone(), StringAttr::new(member.to_string()));
        op
    }

    /// The requirement and its member.
    pub fn entry(&self, ctx: &Context) -> Option<(String, String)> {
        let op = self.get_operation();
        Some((
            string(ctx, op, &ATTR_KEY_MOJITO_SYMBOL)?,
            string(ctx, op, &ATTR_KEY_VALUE)?,
        ))
    }
}

impl Verify for WitnessOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if !parent_is::<ConformanceOp>(ctx, self.get_operation()) {
            return verify_err!(
                self.loc(ctx),
                "a `kgen.witness` sits in a `kgen.conformance`"
            );
        }
        if self.entry(ctx).is_none() {
            return verify_err!(
                self.loc(ctx),
                "a `kgen.witness` names its requirement and its member"
            );
        }
        Ok(())
    }
}

/// `#kgen.trait_symbols<[…]>`: a list of traits, a trait declaration's
/// `immediateParents`. Upstream sorts the list by flattened name; the
/// declaration's `refines` keeps declaration order, which the list keeps.
#[pliron_attr(
    name = "kgen.trait_symbols",
    format = "`<[` vec($0, CharSpace(`,`)) `]>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct TraitSymbolsAttr(pub Vec<String>);

/// Whether `op` sits directly in an op of `T`.
pub(crate) fn parent_is<T: Op>(ctx: &Context, op: Ptr<Operation>) -> bool {
    op.deref(ctx)
        .get_parent_op(ctx)
        .is_some_and(|parent| Operation::is_op::<T>(parent, ctx))
}

/// The string attribute `key` of `op`.
pub(crate) fn string(
    ctx: &Context,
    op: Ptr<Operation>,
    key: &pliron::identifier::Identifier,
) -> Option<String> {
    op.deref(ctx)
        .attributes
        .get::<StringAttr>(key)
        .map(|attr| attr.as_str().to_string())
}
