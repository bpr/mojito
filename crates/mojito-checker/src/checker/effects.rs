//! What a callable's body does to its caller's loans: the transfer and
//! call-through effects the check infers, a call replays
//! (`origins/transfer.rs`), and a package's records hold beside their
//! declarations.
//!
//! An effect names an argument of its callable by the argument's
//! [`argument_slot`](super::origins::argument_slot), as upstream's signature
//! names an argument's origin `*[0,k]`. Upstream has no effect of either kind:
//! a call reads its loans off the callee's declared types (R3588, R3589).

use mojito_checked::ast_type::AstType;
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::kgen::param::order::same_origin;
use mojito_dialect::lit::origin::append_origins;
use pliron::context::Context;

use super::same_each;

/// An effect of either kind.
pub trait Effect: Clone {
    /// Whether the two are one effect, whatever spells the parameters their
    /// origins and types read.
    fn is_same(&self, ctx: &Context, other: &Self) -> bool;
}

/// A loan-transfer effect inferred from a callable's body: an accepted store
/// into an outliving destination (`self` or a parameter) whose loan roots at
/// another parameter or `self`.
///
/// Call sites replay the effect against their actuals, installing the
/// caller-side loan the callee's store implies.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TransferEffect {
    /// An argument's slot, or the place of an owner the callable captures,
    /// projected by the path the store spells.
    #[serde(with = "mojito_dialect::bytecode::recorded")]
    pub dest: ParamKey,
    pub src: TransferSource,
    /// Whether the loan roots at the source parameter's own (borrowed)
    /// storage — a `mut`/`ref` actual's place is loaned at the call — as
    /// opposed to loans merely carried by an owned value moving through.
    pub src_is_place: bool,
    pub mutable: bool,
}

impl Effect for TransferEffect {
    fn is_same(&self, ctx: &Context, other: &Self) -> bool {
        same_origin(ctx, self.dest, other.dest)
            && self.src.is_same(ctx, &other.src)
            && self.src_is_place == other.src_is_place
            && self.mutable == other.mutable
    }
}

/// What a [`TransferEffect`] lends its destination.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum TransferSource {
    /// An argument's slot, or the place of an owner the callable captures.
    Origin(#[serde(with = "mojito_dialect::bytecode::recorded")] ParamKey),
    /// The loans of a stored value of this type, over the callable's
    /// binders, whose origins only a call names.
    Stored(AstType),
}

impl TransferSource {
    fn is_same(&self, ctx: &Context, other: &Self) -> bool {
        match (self, other) {
            (Self::Origin(left), Self::Origin(right)) => same_origin(ctx, *left, *right),
            (Self::Stored(left), Self::Stored(right)) => left.is_equal_canon(ctx, *right),
            _ => false,
        }
    }
}

/// A higher-order transfer residue.
///
/// The callable's body calls through one of its own callable parameters, whose
/// transfer effects are unknowable in the body (a `def(...)` annotation cannot
/// spell effects).
///
/// Each call site — which knows the concrete callable — translates that
/// callable's effects through the recorded argument mapping into effects of
/// THIS callable and replays them against its own actuals.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CallThroughEffect {
    pub callee: CallThroughCallee,
    /// Signature abstraction of each inner-call argument slot.
    pub args: Vec<CallThroughArg>,
}

impl Effect for CallThroughEffect {
    fn is_same(&self, ctx: &Context, other: &Self) -> bool {
        self.callee == other.callee
            && same_each(&self.args, &other.args, |left, right| {
                left.is_same(ctx, right)
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CallThroughCallee {
    /// An ordinary runtime parameter with a function type (its slot index).
    RuntimeParam(usize),
    /// A compile-time callable value parameter (its declaration name).
    ValueParam(String),
}

/// How one inner-call actual maps to the enclosing signature.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CallThroughArg {
    /// The actual's own place, when rooted at the enclosing signature.
    #[serde(with = "mojito_dialect::bytecode::recorded")]
    pub place: Option<ParamKey>,
    /// Origins carried by the actual that abstract to the signature.
    #[serde(with = "mojito_dialect::bytecode::recorded")]
    pub carried: Vec<ParamKey>,
    /// Whether the actual's place or carried loans root at frame-local
    /// storage — an escape if the inner callee stores them outward.
    pub local: bool,
}

impl CallThroughArg {
    /// Add each of `origins` that is not carried yet.
    pub fn carry(&mut self, ctx: &Context, origins: impl IntoIterator<Item = ParamKey>) {
        append_origins(ctx, &mut self.carried, origins);
    }

    fn is_same(&self, ctx: &Context, other: &Self) -> bool {
        let same = |left: &ParamKey, right: &ParamKey| same_origin(ctx, *left, *right);
        same_each(self.place.as_slice(), other.place.as_slice(), same)
            && same_each(&self.carried, &other.carried, same)
            && self.local == other.local
    }
}

/// Add `effect` to `effects` unless one of them is the same.
pub fn add_effect<E: Effect>(ctx: &Context, effects: &mut Vec<E>, effect: E) {
    if !effects.iter().any(|known| known.is_same(ctx, &effect)) {
        effects.push(effect);
    }
}

/// Whether the two summaries hold the same effects in the same order.
pub fn same_effects<E: Effect>(ctx: &Context, left: &[E], right: &[E]) -> bool {
    same_each(left, right, |left, right| left.is_same(ctx, right))
}
