//! What a type's shape alone says of the traits it conforms to: the rules of
//! [`mojito_dialect::conformance`], upstream's `TriBool` answers over its
//! `ASTType`, and the closure trait a closure's storage struct shows as.
//!
//! A struct's conformance is its declaration's and a type parameter's its
//! bounds', which `Checker::conformance` reads.

use mojito_dialect::conformance;
use mojito_dialect::conformance::Conformance;
use mojito_dialect::display::{PrinterContext, storage_closure_trait};
use mojito_dialect::lit::signature::PayloadEnvironment;
use mojito_dialect::lit::types::StructType;
use pliron::context::Context;

use super::AstType;

/// What answers for a component of an aggregate: whether it conforms to the
/// named trait.
pub type ElementAnswer<'a> = dyn FnMut(AstType, &str) -> Conformance + 'a;

impl AstType {
    /// Whether the type's shape alone decides its conformance to the built-in
    /// trait `trait_name`, and how; `None` where a declaration or a parameter's
    /// bounds decide.
    #[must_use]
    pub fn leaf_conformance(
        self,
        ctx: &Context,
        trait_name: &str,
        element: &mut ElementAnswer<'_>,
    ) -> Option<Conformance> {
        let element = &mut |ty, name: &str| element(Self(ty), name);
        conformance::leaf_conforms(ctx, self.0, trait_name, element)
    }

    /// How the type conforms to the library trait `trait_name`, as the
    /// upstream struct it stands in for declares.
    #[must_use]
    pub fn modeled_conformance(
        self,
        ctx: &Context,
        trait_name: &str,
        element: &mut ElementAnswer<'_>,
    ) -> Conformance {
        let element = &mut |ty, name: &str| element(Self(ty), name);
        conformance::modeled_declares(ctx, self.0, trait_name, element)
    }

    /// Whether a closed `conforms_to` of the type is `False` for every trait,
    /// as that of a raw MLIR type is.
    #[must_use]
    pub fn reflects_no_conformance(self, ctx: &Context) -> bool {
        conformance::reflects_no_conformance(ctx, self.0)
    }

    /// Whether `==` compares the type's values as scalars that are no number.
    #[must_use]
    pub fn is_scalar(self, ctx: &Context) -> bool {
        self.is_bool(ctx) || self.is_string_literal(ctx)
    }

    /// Whether the type is a numeric literal's, or `Int`, `UInt`, or
    /// `Float64`.
    #[must_use]
    pub fn is_numeric(self, ctx: &Context) -> bool {
        self.is_numeric_literal(ctx) || self.has_host_scalar_value(ctx)
    }

    /// Whether the type is a `SIMD`, or a literal's that materializes to one:
    /// what the hidden `$SIMD` bound admits.
    #[must_use]
    pub fn is_simd_valued(self, ctx: &Context) -> bool {
        self.simd_slots(ctx).is_some()
    }

    /// Whether the type is a thin function's, generic or not, which upstream
    /// passes in a register and copies bitwise.
    #[must_use]
    pub fn is_thin_callable(self, ctx: &Context) -> bool {
        self.callable(ctx)
            .is_some_and(|func| func.metadata.origins.environment == PayloadEnvironment::Thin)
    }

    /// The closure trait the type shows as, when it is a closure's storage
    /// struct whose trait `printer`'s declarations answer.
    #[must_use]
    pub fn storage_closure_trait(self, ctx: &Context, printer: PrinterContext<'_>) -> Option<Self> {
        let applied = self.dyn_cast::<StructType>(ctx)?;
        storage_closure_trait(printer, &applied).map(Self)
    }
}
