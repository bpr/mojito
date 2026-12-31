//! A function read as a compile-time value.

use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::kgen::param::order::same_argument;
use mojito_dialect::kgen::param::value::{PayloadValue, constant};
use mojito_dialect::mojito::InferType;
use mojito_dialect::types::PayloadTyArg;
use pliron::context::Context;

/// The symbol of a function with the arguments its bracket bound (`twice[4]`),
/// in declaration order: upstream's `#kgen.func.symbol`. No argument names the
/// function itself.
#[derive(Debug, Clone)]
pub(super) struct FunctionSymbol {
    pub(super) symbol: String,
    pub(super) arguments: Vec<PayloadTyArg>,
}

impl FunctionSymbol {
    /// The function `symbol` itself.
    pub(super) fn bare(symbol: impl Into<String>) -> Self {
        Self {
            symbol: symbol.into(),
            arguments: Vec::new(),
        }
    }

    /// The function `value` is the symbol of. `None` for any other value.
    pub(super) fn of_constant(ctx: &Context, value: ParamKey) -> Option<Self> {
        match value.value(ctx)? {
            PayloadValue::FuncSymbol { symbol, arguments } => Some(Self {
                symbol: symbol.clone(),
                arguments: arguments.clone(),
            }),
            _ => None,
        }
    }

    /// This symbol as a constant, which types it by no signature.
    pub(super) fn constant(self, ctx: &Context) -> ParamKey {
        let value = PayloadValue::FuncSymbol {
            symbol: self.symbol,
            arguments: self.arguments,
        };
        constant(ctx, InferType::get(ctx).into(), value)
    }

    /// Whether this names the function itself, at no argument.
    pub(super) const fn is_bare(&self) -> bool {
        self.arguments.is_empty()
    }

    /// Whether `self` and `other` are one function at the same arguments.
    pub(super) fn is_same(&self, ctx: &Context, other: &Self) -> bool {
        self.symbol == other.symbol && self.binds_same(ctx, other)
    }

    /// Whether `self` and `other`, of any two functions, bind the same
    /// arguments.
    pub(super) fn binds_same(&self, ctx: &Context, other: &Self) -> bool {
        self.arguments.len() == other.arguments.len()
            && (self.arguments.iter())
                .zip(&other.arguments)
                .all(|(left, right)| same_argument(ctx, left, right))
    }
}
